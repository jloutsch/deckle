// SPDX-License-Identifier: GPL-3.0-only
//! A book's XHTML file as an owned, mutable element tree, parsed and cleaned the way Calibre
//! parses it for its conversion pipeline (`ebooks/oeb/parse_utils.py` `parse_html`, phase 2
//! plan Task 4).
//!
//! [`parse`] decodes the bytes ([`Error`] when it cannot), reads them as XML and, when they are
//! not well-formed, as HTML with `html5ever`, then cleans the tree as Calibre does. The tree is
//! lxml's model: elements, and comments and processing instructions as child nodes (both
//! [`Dom::is_comment`]), each node with the text before its first child (`text`, a comment's
//! own text) and the text after it (`tail`). [`Dom::children`] and the siblings count every
//! child node, as lxml's `len(elem)` and `getnext()` do; [`Dom::descendants`], [`Dom::path`]
//! and [`Dom::index_in_parent`] count elements only. Names (tags, attribute names, namespaces)
//! are stored once each in a table. Element names are kept as Calibre keeps them (as written on
//! the XML path, in lower case on the HTML one), attributes by their qualified name
//! (`epub:type`).
//!
//! Hostile input: every walk is a loop over the arena, never recursion; no element is deeper
//! than [`MAX_DEPTH`] below the root (a comment, which has no children, can be one level below
//! the deepest); the HTML parser stops at a node budget linear in the input, comments counted.

mod clean;
mod moved;
mod parse;
mod structure;
mod write;

pub(crate) use parse::decode;
pub use parse::parse;
pub(crate) use parse::{from_xml, py_space};
pub use structure::{generated_toc, mark_chapters};
pub use write::to_xhtml;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use deckle_limits::MAX_DEPTH;
use moved::{Moved, Moves, Role};

/// The XHTML namespace.
pub(crate) const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";
/// The SVG namespace.
pub(crate) const SVG_NS: &str = "http://www.w3.org/2000/svg";
/// The namespace of the `xml:` prefix.
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// Why a file could not be read as a tree.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Read as HTML, it builds far more elements and attributes than its size accounts for
    /// (the HTML parsing algorithm copies open formatting elements, attributes and all, into
    /// every paragraph), or more than [`deckle_limits::MAX_DOM_NODES`], so the parse was
    /// stopped.
    #[error("this file builds more than {0} elements and attributes when read as HTML")]
    TooLarge(usize),
    /// Read as XML, it holds more than [`deckle_limits::MAX_DOM_NODES`] nodes.
    #[error("this file holds more than {0} elements and runs of text")]
    TooManyNodes(usize),
    /// Read as XML (`deckle_limits::parse_xml_limiting_attributes`) or as HTML, a start tag has
    /// more than [`deckle_limits::MAX_TAG_ATTRIBUTES`] attributes.
    #[error("this file has a start tag of more than {0} attributes")]
    TooManyAttributes(usize),
    /// Read as HTML (it is not XML `deckle_limits::parse_xml` reads), its elements nest more
    /// than `MAX_DEPTH` deep. Calibre falls back to libxml2's HTML parser there
    /// (DIVERGENCES.md, "XHTML that is not well-formed").
    #[error("this file is nested more than {MAX_DEPTH} levels deep")]
    TooDeep,
    /// The entities its DOCTYPE defines expand to more than
    /// [`deckle_limits::MAX_ENTITY_TEXT`] of text (DIVERGENCES.md, "Entities a file defines").
    #[error("this file's own entities make more than {} MiB of text", .0 >> 20)]
    EntityText(u64),
    /// Read as XML, its DOCTYPE declares more than [`deckle_limits::MAX_ENTITY_DECLS`]
    /// entities.
    #[error("this file declares more than {0} entities")]
    TooManyEntities(usize),
    /// The conversion's deadline passed while the file was read as HTML ([`crate::cancel`]).
    #[error("this book took too long to convert")]
    TimedOut,
}

impl From<crate::cancel::TimedOut> for Error {
    fn from(_: crate::cancel::TimedOut) -> Error {
        Error::TimedOut
    }
}

/// A node of a [`Dom`]: an element, or a comment or processing instruction
/// ([`Dom::is_comment`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u32);

impl NodeId {
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// An index into [`Dom`]'s table of names: tags, attribute names and namespace URIs, each
/// stored once. [`NO_NS`] is the empty string, no namespace.
type Name = u32;
const NO_NS: Name = 0;

#[derive(Debug, Clone)]
struct Attr {
    /// The qualified name as written: `class`, `epub:type`, `xml:lang`.
    name: Name,
    /// The namespace URI of a prefixed name.
    ns: Name,
    value: String,
}

#[derive(Debug, Clone)]
struct Element {
    tag: Name,
    ns: Name,
    attrs: Vec<Attr>,
    text: String,
    tail: String,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    /// Its index in its parent's `children`.
    pos: u32,
    /// How many elements come before it in its parent's `children`: an element's index among
    /// its element siblings.
    epos: u32,
    /// A comment or processing instruction: no name, no attributes, no children; `text` is its
    /// content (a processing instruction's value).
    comment: bool,
    /// Named `span` for one extraction ([`Dom::walk_as_span`]).
    span: Cell<bool>,
    /// Named `div` for one extraction ([`Dom::walk_as_div`]).
    div: Cell<bool>,
    /// Unwrapped, but still in the tree: [`Dom::parent`] passes over it ([`Dom::pass_over`]).
    passed: Cell<bool>,
}

/// An element tree in an arena. Removed elements stay in the arena, detached.
#[derive(Debug, Clone)]
pub struct Dom {
    nodes: Vec<Element>,
    root: NodeId,
    names: Vec<Box<str>>,
    name_ids: BTreeMap<Box<str>, Name>,
    /// The nodes moved for one extraction ([`Dom::move_first`]).
    moves: Moves,
}

impl Dom {
    /// A tree of one element.
    fn new(tag: &str, ns: Option<&str>) -> Dom {
        let mut dom = Dom {
            nodes: Vec::new(),
            root: NodeId(0),
            names: Vec::new(),
            name_ids: BTreeMap::new(),
            moves: Moves::default(),
        };
        dom.intern("");
        dom.root = dom.alloc(tag, ns, Vec::new());
        dom
    }

    /// `s`'s index in the table of names, added if it is new.
    fn intern(&mut self, s: &str) -> Name {
        if let Some(&id) = self.name_ids.get(s) {
            return id;
        }
        let id = Name::try_from(self.names.len()).unwrap_or(Name::MAX);
        self.names.push(s.into());
        self.name_ids.insert(s.into(), id);
        id
    }

    fn name(&self, id: Name) -> &str {
        self.names.get(id as usize).map_or("", |s| s)
    }

    fn ns_name(&self, id: Name) -> Option<&str> {
        (id != NO_NS).then(|| self.name(id))
    }

    /// An attribute for [`Dom::alloc`].
    fn new_attr(&mut self, name: &str, ns: Option<&str>, value: String) -> Attr {
        Attr {
            name: self.intern(name),
            ns: ns.map_or(NO_NS, |n| self.intern(n)),
            value,
        }
    }

    fn alloc(&mut self, tag: &str, ns: Option<&str>, attrs: Vec<Attr>) -> NodeId {
        // The arena holds at most one element per three bytes of input, or the HTML parser's
        // budget, far below u32::MAX for any file the archive reader hands over.
        let id = NodeId(u32::try_from(self.nodes.len()).unwrap_or(u32::MAX));
        let (tag, ns) = (self.intern(tag), ns.map_or(NO_NS, |n| self.intern(n)));
        self.nodes.push(Element {
            tag,
            ns,
            attrs,
            text: String::new(),
            tail: String::new(),
            parent: None,
            children: Vec::new(),
            pos: 0,
            epos: 0,
            comment: false,
            span: Cell::new(false),
            div: Cell::new(false),
            passed: Cell::new(false),
        });
        id
    }

    /// A new comment (or processing instruction) holding `text`, with no parent.
    fn alloc_comment(&mut self, text: &str) -> NodeId {
        let n = self.alloc("", None, Vec::new());
        let e = self.el_mut(n);
        e.comment = true;
        text.clone_into(&mut e.text);
        n
    }

    fn el(&self, n: NodeId) -> &Element {
        &self.nodes[n.index()]
    }

    fn el_mut(&mut self, n: NodeId) -> &mut Element {
        &mut self.nodes[n.index()]
    }

    /// The root element, `<html>` once cleaned.
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// Whether `n` is a comment or processing instruction, not an element.
    pub fn is_comment(&self, n: NodeId) -> bool {
        self.el(n).comment
    }

    /// The element's local name, as Calibre keeps it (see the module documentation); empty for
    /// a comment.
    pub fn tag(&self, n: NodeId) -> &str {
        let e = self.el(n);
        if e.span.get() {
            "span"
        } else if e.div.get() {
            "div"
        } else {
            self.name(e.tag)
        }
    }

    /// Names `n` `span`, in its own namespace, or gives it back its own name: kfxgen renames a
    /// block drawn inline for one extraction and puts its tag back after (`62ea586`), and every
    /// reader of the tree in between sees a `<span>`. Through a shared tree, as the walk and
    /// the style resolver both hold it.
    pub(crate) fn walk_as_span(&self, n: NodeId, span: bool) {
        self.el(n).span.set(span);
    }

    /// Whether `n` is named `span` for now by [`Dom::walk_as_span`].
    pub(crate) fn walked_as_span(&self, n: NodeId) -> bool {
        self.el(n).span.get()
    }

    /// Names `n` `div`, in its own namespace, or gives it back its own name: kfxgen renames a
    /// picture in a span drawn as a block for one extraction, so the walk splits the paragraph
    /// round it, and puts its tag back after (`987304d`). As [`Dom::walk_as_span`].
    pub(crate) fn walk_as_div(&self, n: NodeId, div: bool) {
        self.el(n).div.set(div);
    }

    /// Whether `n` is named `div` for now by [`Dom::walk_as_div`].
    pub(crate) fn walked_as_div(&self, n: NodeId) -> bool {
        self.el(n).div.get()
    }

    /// The element's namespace URI; None for an element in no namespace.
    pub fn namespace(&self, n: NodeId) -> Option<&str> {
        self.ns_name(self.el(n).ns)
    }

    /// lxml's `QName(elem)`: (namespace URI, local name), what Clark notation `{ns}tag` names.
    pub fn qualified(&self, n: NodeId) -> (Option<&str>, &str) {
        (self.namespace(n), self.tag(n))
    }

    fn set_namespace(&mut self, n: NodeId, ns: Option<&str>) {
        let id = ns.map_or(NO_NS, |s| self.intern(s));
        self.el_mut(n).ns = id;
    }

    /// The value of the attribute of qualified name `name`.
    pub fn attr(&self, n: NodeId, name: &str) -> Option<&str> {
        let id = *self.name_ids.get(name)?;
        self.el(n)
            .attrs
            .iter()
            .find(|a| a.name == id)
            .map(|a| a.value.as_str())
    }

    /// lxml's `elem.get('{namespace_uri}local')`: the value of the attribute in that namespace
    /// with that local name, whatever prefix the file gave it; `namespace_uri` empty for an
    /// attribute in no namespace.
    pub fn attr_ns(&self, n: NodeId, namespace_uri: &str, local: &str) -> Option<&str> {
        let ns = *self.name_ids.get(namespace_uri)?;
        self.el(n)
            .attrs
            .iter()
            .find(|a| {
                let name = self.name(a.name);
                let name = match a.ns {
                    NO_NS => name,
                    _ => name.split_once(':').map_or(name, |(_, l)| l),
                };
                a.ns == ns && name == local
            })
            .map(|a| a.value.as_str())
    }

    /// The element's attributes in order: (qualified name, namespace URI, value).
    pub fn attrs(&self, n: NodeId) -> impl Iterator<Item = (&str, Option<&str>, &str)> {
        self.el(n)
            .attrs
            .iter()
            .map(|a| (self.name(a.name), self.ns_name(a.ns), a.value.as_str()))
    }

    /// Sets the attribute `name` (a name in no namespace, or one already on the element) to
    /// `value`, or removes it when `value` is None. A new attribute goes last.
    pub fn set_attr(&mut self, n: NodeId, name: &str, value: Option<&str>) {
        let id = self.intern(name);
        let attrs = &mut self.el_mut(n).attrs;
        let at = attrs.iter().position(|a| a.name == id);
        match (at, value) {
            (Some(i), Some(v)) => v.clone_into(&mut attrs[i].value),
            (Some(i), None) => {
                attrs.remove(i);
            }
            (None, Some(v)) => attrs.push(Attr {
                name: id,
                ns: NO_NS,
                value: v.to_owned(),
            }),
            (None, None) => {}
        }
    }

    /// The parent element; None for the root and for a removed node. An element marked
    /// [`Dom::pass_over`] is passed over: its parent is given in its place.
    pub fn parent(&self, n: NodeId) -> Option<NodeId> {
        let mut p = self.up(n);
        while let Some(q) = p.filter(|&q| self.el(q).passed.get()) {
            p = self.up(q);
        }
        p
    }

    /// The parent element, a move under way followed ([`Dom::move_first`]): the moved node's
    /// is the element it moved into.
    fn up(&self, n: NodeId) -> Option<NodeId> {
        match self.moves.role(n) {
            Some(Role::Node(i)) => self.moves.get(i).map(|m| m.into),
            _ => self.el(n).parent,
        }
    }

    /// `n`'s index among its parent's child nodes and among its child elements, a move under
    /// way followed: the moved node is the first of its new parent's, those after it in its
    /// old parent's one sooner, and its new parent's others one later.
    fn place(&self, n: NodeId) -> (u32, u32) {
        let e = self.el(n);
        let own = (e.pos, e.epos);
        let Some(p) = e.parent else {
            return own;
        };
        if let Some(Role::Node(_)) = self.moves.role(n) {
            return (0, 0);
        }
        match self.moves.role(p) {
            Some(Role::From(i)) => match self.moves.get(i) {
                // The moved node is an element before it.
                Some(m) if e.pos > m.pos => (e.pos - 1, e.epos - 1),
                _ => own,
            },
            Some(Role::Into(_)) => (e.pos + 1, e.epos + 1),
            _ => own,
        }
    }

    /// Moves `n` for one extraction to be `into`'s first child, `tail` its tail there and
    /// `into`'s text empty, as kfxgen cbdec7b's `_initial_into_box` moves a floated initial
    /// into the box after it (lxml takes the node's tail with it): every reader of the tree
    /// sees the moved tree ([`Dom::parent`] and [`Dom::ancestors`], [`Dom::children`] and the
    /// walks over them, the siblings and indexes, [`Dom::text`] and [`Dom::tail`],
    /// [`Dom::path`]) until [`Dom::put_back`]. Through a shared tree, as [`Dom::walk_as_span`].
    /// False, and nothing moved, when `n` or `into` is a comment (or processing instruction),
    /// `n` has no parent, or `n`, its parent or `into` is in a move under way already.
    pub(crate) fn move_first(&self, n: NodeId, into: NodeId, tail: String) -> bool {
        // An element only: [`Dom::place`] counts it among its old parent's child elements.
        if self.el(n).comment || self.el(into).comment {
            return false;
        }
        let Some(from) = self.up(n) else {
            return false;
        };
        let pos = self.place(n).0;
        let from_children = (self.children(from).iter().copied())
            .filter(|&c| c != n)
            .collect();
        let into_children = std::iter::once(n)
            .chain(self.children(into).iter().copied())
            .collect();
        self.moves.start(Moved {
            node: n,
            from,
            into,
            pos,
            from_children,
            into_children,
            tail,
        })
    }

    /// Ends [`Dom::move_first`]'s move of `n`: the tree is as it was.
    pub(crate) fn put_back(&self, n: NodeId) {
        self.moves.end(n);
    }

    /// Marks `n` as unwrapped while it is still in the tree, or clears the mark. kfxgen
    /// unwraps a deep file's wrappers one by one, reading each next one's style through the
    /// parents left (`_flatten_deep_nesting`); the port decides them all with one resolver,
    /// which holds the tree, then takes them out ([`Dom::unwrap`]). Through a shared tree, as
    /// [`Dom::walk_as_span`].
    pub(crate) fn pass_over(&self, n: NodeId, passed: bool) {
        self.el(n).passed.set(passed);
    }

    /// kfxgen's `_unwrap(elem)` (`converter.py`, 3641f3d): `n`'s text and child nodes put in
    /// its place, its tail after them, `n` taken out. An id it has stays as an empty `<a id>`
    /// in its namespace, first among them, holding its text as tail, so links to it still
    /// land. The root and a removed node are left as they are. Clears [`Dom::pass_over`].
    pub(crate) fn unwrap(&mut self, n: NodeId) {
        self.el(n).passed.set(false);
        let Some(p) = self.el(n).parent else {
            return;
        };
        let mut kids = std::mem::take(&mut self.el_mut(n).children);
        let mut text = std::mem::take(&mut self.el_mut(n).text);
        if let Some(id) = self.attr(n, "id").filter(|id| !id.is_empty()) {
            let id = id.to_owned();
            let attr = self.new_attr("id", None, id);
            let mark = self.alloc("a", None, vec![attr]);
            let ns = self.el(n).ns;
            let m = self.el_mut(mark);
            m.ns = ns;
            m.tail = std::mem::take(&mut text);
            kids.insert(0, mark);
        }
        let pos = self.el(n).pos as usize;
        // `prev`: the node before `n`, or none, where its text and (with no children) its
        // tail go.
        let prev = pos.checked_sub(1).map(|i| self.el(p).children[i]);
        self.add_text(p, prev, &text);
        let tail = std::mem::take(&mut self.el_mut(n).tail);
        let last = kids.last().copied().or(prev);
        for &k in &kids {
            self.el_mut(k).parent = Some(p);
        }
        self.el_mut(p).children.splice(pos..=pos, kids);
        self.el_mut(n).parent = None;
        self.renumber(p, pos);
        self.add_text(p, last, &tail);
    }

    /// `_unwrap`'s `add_text`: `s` after `after`'s tail, or after `parent`'s text when None.
    fn add_text(&mut self, parent: NodeId, after: Option<NodeId>, s: &str) {
        match after {
            Some(a) => self.el_mut(a).tail.push_str(s),
            None => self.el_mut(parent).text.push_str(s),
        }
    }

    /// lxml's `iterancestors()`: the parent, its parent, and so on up to the root.
    pub fn ancestors(&self, n: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.up(n), |&p| self.up(p))
    }

    /// The child nodes, comments included, in order: lxml's `list(elem)`.
    pub fn children(&self, n: NodeId) -> &[NodeId] {
        match self.moves.role(n) {
            Some(Role::From(i)) => {
                if let Some(m) = self.moves.get(i) {
                    return &m.from_children;
                }
            }
            Some(Role::Into(i)) => {
                if let Some(m) = self.moves.get(i) {
                    return &m.into_children;
                }
            }
            _ => {}
        }
        &self.el(n).children
    }

    /// The child elements, comments left out, in order.
    pub(crate) fn child_elements(&self, n: NodeId) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        self.children(n)
            .iter()
            .copied()
            .filter(|&c| !self.el(c).comment)
    }

    /// How many child elements `n` has, comments left out.
    pub(crate) fn element_count(&self, n: NodeId) -> usize {
        self.children(n).last().map_or(0, |&c| {
            self.place(c).1 as usize + usize::from(!self.el(c).comment)
        })
    }

    /// `:empty` as kgcss matches it: no child element, no text, and no child (a comment) with a
    /// tail (probed in calibre 9.21: `<!--c-->` alone is empty,
    /// `<!--c-->t` and `<!--c--> ` are not).
    pub(crate) fn is_empty(&self, n: NodeId) -> bool {
        self.text(n).is_empty()
            && self
                .children(n)
                .iter()
                .all(|&c| self.el(c).comment && self.tail(c).is_empty())
    }

    /// The element's index among its parent's child elements, comments left out; 0 for the
    /// root and for a removed element.
    pub fn index_in_parent(&self, n: NodeId) -> usize {
        match self.el(n).parent {
            Some(_) => self.place(n).1 as usize,
            None => 0,
        }
    }

    /// lxml's `parent.index(n)`: `n`'s index among all its parent's child nodes, comments
    /// counted; 0 for the root and for a removed node.
    pub(crate) fn node_index(&self, n: NodeId) -> usize {
        match self.el(n).parent {
            Some(_) => self.place(n).0 as usize,
            None => 0,
        }
    }

    /// The child node of the same parent just before `n`, a comment or an element: lxml's
    /// `getprevious()`.
    pub fn prev_sibling(&self, n: NodeId) -> Option<NodeId> {
        let p = self.up(n)?;
        let i = (self.place(n).0 as usize).checked_sub(1)?;
        self.children(p).get(i).copied()
    }

    /// The child node of the same parent just after `n`, a comment or an element: lxml's
    /// `getnext()`.
    pub fn next_sibling(&self, n: NodeId) -> Option<NodeId> {
        let p = self.up(n)?;
        self.children(p).get(self.place(n).0 as usize + 1).copied()
    }

    /// The element of the same parent just before `n`, comments passed over.
    pub(crate) fn prev_element(&self, n: NodeId) -> Option<NodeId> {
        let mut at = self.prev_sibling(n)?;
        while self.el(at).comment {
            at = self.prev_sibling(at)?;
        }
        Some(at)
    }

    /// The element of the same parent just after `n`, comments passed over.
    pub(crate) fn next_element(&self, n: NodeId) -> Option<NodeId> {
        let mut at = self.next_sibling(n)?;
        while self.el(at).comment {
            at = self.next_sibling(at)?;
        }
        Some(at)
    }

    /// lxml's `text`: the text before the first child node; a comment's own text.
    pub fn text(&self, n: NodeId) -> &str {
        match self.moves.role(n) {
            // `box.text = None`: it is the moved node's tail now.
            Some(Role::Into(_)) => "",
            _ => &self.el(n).text,
        }
    }

    /// lxml's `tail`: the text after the node, before its next sibling.
    pub fn tail(&self, n: NodeId) -> &str {
        if let Some(Role::Node(i)) = self.moves.role(n)
            && let Some(m) = self.moves.get(i)
        {
            return &m.tail;
        }
        &self.el(n).tail
    }

    /// Sets lxml's `text` of `n`.
    pub fn set_text(&mut self, n: NodeId, text: &str) {
        text.clone_into(&mut self.el_mut(n).text);
    }

    /// Sets lxml's `tail` of `n`.
    pub fn set_tail(&mut self, n: NodeId, tail: &str) {
        tail.clone_into(&mut self.el_mut(n).tail);
    }

    /// A new, empty element named `tag`, in `parent`'s namespace, after its last child.
    pub fn append_child(&mut self, parent: NodeId, tag: &str) -> NodeId {
        let ns = self.el(parent).ns;
        let n = self.alloc(tag, None, Vec::new());
        self.el_mut(n).ns = ns;
        self.attach(parent, n);
        n
    }

    /// A new, empty element named `tag`, in `at`'s namespace, just before `at`
    /// ([`Dom::insert_many_before`] for one). When `at` is the root or has been removed, the new
    /// element is put nowhere: it is returned with no parent and the tree is unchanged.
    pub fn insert_before(&mut self, at: NodeId, tag: &str) -> NodeId {
        self.insert_many_before(&[(at, tag)])[0]
    }

    /// For each `(at, tag)`, a new, empty element named `tag`, in `at`'s namespace, just before
    /// `at`; several before the same element go in the order given. Each parent's children are
    /// rebuilt once, however many go in. Returns the new elements in the order given; one whose
    /// `at` is the root or removed has no parent, as [`Dom::insert_before`] says.
    pub fn insert_many_before(&mut self, items: &[(NodeId, &str)]) -> Vec<NodeId> {
        // One: shift the siblings after it, not rebuild them all.
        if let [(at, tag)] = items {
            let ns = self.el(*at).ns;
            let n = self.alloc(tag, None, Vec::new());
            self.el_mut(n).ns = ns;
            if let Some(p) = self.el(*at).parent {
                let pos = self.el(*at).pos as usize;
                self.el_mut(p).children.insert(pos, n);
                self.el_mut(n).parent = Some(p);
                self.renumber(p, pos);
            }
            return vec![n];
        }
        let mut made = Vec::with_capacity(items.len());
        // parent → (position of `at`, order given, new element)
        let mut by_parent: BTreeMap<NodeId, Vec<(u32, usize, NodeId)>> = BTreeMap::new();
        for (i, &(at, tag)) in items.iter().enumerate() {
            let ns = self.el(at).ns;
            let n = self.alloc(tag, None, Vec::new());
            self.el_mut(n).ns = ns;
            made.push(n);
            if let Some(p) = self.el(at).parent {
                by_parent
                    .entry(p)
                    .or_default()
                    .push((self.el(at).pos, i, n));
            }
        }
        for (p, mut new) in by_parent {
            new.sort_unstable();
            let old = std::mem::take(&mut self.el_mut(p).children);
            let mut kids = Vec::with_capacity(old.len() + new.len());
            let mut next = new.into_iter().peekable();
            for (i, c) in old.into_iter().enumerate() {
                while let Some((_, _, n)) = next.next_if(|&(pos, ..)| pos as usize == i) {
                    kids.push(n);
                }
                kids.push(c);
            }
            for &c in &kids {
                self.el_mut(c).parent = Some(p);
            }
            self.el_mut(p).children = kids;
            self.renumber(p, 0);
        }
        made
    }

    /// Takes `n` and everything under it out of the tree ([`Dom::remove_many`] for one).
    pub fn remove(&mut self, n: NodeId) {
        self.remove_many(&[n]);
    }

    /// Takes each of `nodes` and everything under it out of the tree. A removed node's tail
    /// stays where it was: it joins the tail of the nearest earlier sibling (a comment or an
    /// element) not removed, or the parent's text (`parse_utils.py` `parse_html`'s
    /// `remove_elem`, applied in document order). The root, an element already removed and a
    /// repeat are passed over. Each parent's children are compacted once, however many go.
    pub fn remove_many(&mut self, nodes: &[NodeId]) {
        // One: shift the siblings after it, not rebuild them all.
        if let [n] = nodes {
            let n = *n;
            let Some(p) = self.el(n).parent else {
                return;
            };
            let pos = self.el(n).pos as usize;
            let tail = std::mem::take(&mut self.el_mut(n).tail);
            match pos.checked_sub(1).map(|i| self.el(p).children[i]) {
                Some(prev) => self.el_mut(prev).tail.push_str(&tail),
                None => self.el_mut(p).text.push_str(&tail),
            }
            self.el_mut(p).children.remove(pos);
            self.renumber(p, pos);
            self.el_mut(n).parent = None;
            return;
        }
        // (parent, position, element), in document order within each parent.
        let mut gone: Vec<(NodeId, u32, NodeId)> = nodes
            .iter()
            .filter_map(|&n| Some((self.el(n).parent?, self.el(n).pos, n)))
            .collect();
        gone.sort_unstable();
        gone.dedup();
        let removed: BTreeSet<NodeId> = gone.iter().map(|g| g.2).collect();
        // For a removed element: the nearest earlier sibling not removed.
        let mut prev_kept: BTreeMap<NodeId, Option<NodeId>> = BTreeMap::new();
        for &(p, pos, n) in &gone {
            let prev = (pos as usize).checked_sub(1).and_then(|i| {
                let s = self.el(p).children[i];
                if removed.contains(&s) {
                    prev_kept.get(&s).copied().flatten()
                } else {
                    Some(s)
                }
            });
            prev_kept.insert(n, prev);
            let tail = std::mem::take(&mut self.el_mut(n).tail);
            match prev {
                Some(s) => self.el_mut(s).tail.push_str(&tail),
                None => self.el_mut(p).text.push_str(&tail),
            }
        }
        let mut last = None;
        for &(p, ..) in &gone {
            if last == Some(p) {
                continue;
            }
            last = Some(p);
            let mut kids = std::mem::take(&mut self.el_mut(p).children);
            kids.retain(|c| !removed.contains(c));
            self.el_mut(p).children = kids;
            self.renumber(p, 0);
        }
        for n in removed {
            self.el_mut(n).parent = None;
        }
    }

    /// Takes each of `nodes` out of the tree with its tail, as lxml's `remove` does (Calibre's
    /// own removals, not `remove_elem`): [`Dom::remove_many`] once their tails are dropped.
    pub(crate) fn remove_many_with_tails(&mut self, nodes: &[NodeId]) {
        for &n in nodes {
            self.el_mut(n).tail.clear();
        }
        self.remove_many(nodes);
    }

    /// Renames `n` to `tag`, in the same namespace.
    pub fn rename(&mut self, n: NodeId, tag: &str) {
        let id = self.intern(tag);
        self.el_mut(n).tag = id;
    }

    /// The element's path from the root: its index among its parent's child elements, for
    /// each ancestor below the root and itself (the `nodes` paths of
    /// `cascade/<book>/styles/NNN.json`). Empty for the root.
    pub fn path(&self, n: NodeId) -> Vec<u32> {
        let mut path = Vec::new();
        let mut at = n;
        while let Some(p) = self.up(at) {
            path.push(self.place(at).1);
            at = p;
        }
        path.reverse();
        path
    }

    /// The root and every element under it, in document order; comments left out.
    pub fn descendants(&self) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack = vec![self.root];
        std::iter::from_fn(move || {
            let n = stack.pop()?;
            stack.extend(self.child_elements(n).rev());
            Some(n)
        })
    }

    /// lxml's `elem.iter()`: `n`, then every node under it in document order, comments and
    /// processing instructions included.
    pub fn subtree(&self, n: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack = vec![n];
        std::iter::from_fn(move || {
            let m = stack.pop()?;
            stack.extend(self.children(m).iter().rev());
            Some(m)
        })
    }

    /// lxml's `''.join(elem.itertext())`: `n`'s text, then the text and tail of each element
    /// under it and the tail of each comment under it, in document order. A comment's own text
    /// is left out, and `n`'s tail; a comment's `itertext` is empty.
    pub fn itertext(&self, n: NodeId) -> String {
        self.itertext_except(n, |_| false)
    }

    /// [`Self::itertext`] without the text inside each element under `n` that `skip` names
    /// (its own text and everything under it); its tail is kept, as it follows the element.
    pub fn itertext_except(&self, n: NodeId, skip: impl Fn(NodeId) -> bool) -> String {
        let mut out = String::new();
        if self.el(n).comment {
            return out;
        }
        // (node, entering): an element's text and children on entering, its tail on leaving.
        let mut stack = vec![(n, true)];
        while let Some((m, entering)) = stack.pop() {
            if !entering || self.el(m).comment {
                out.push_str(self.tail(m));
                continue;
            }
            if m != n {
                stack.push((m, false));
                if skip(m) {
                    continue;
                }
            }
            out.push_str(self.text(m));
            stack.extend(self.children(m).iter().rev().map(|&c| (c, true)));
        }
        out
    }

    /// The bytes of text the tree holds: every node's text and tail (a comment's or processing
    /// instruction's content among them) and every attribute's value, detached nodes too.
    pub fn held_text_len(&self) -> usize {
        (self.nodes.iter())
            .map(|e| {
                (e.attrs.iter()).map(|a| a.value.len()).fold(
                    e.text.len().saturating_add(e.tail.len()),
                    usize::saturating_add,
                )
            })
            .fold(0, usize::saturating_add)
    }

    /// The bytes [`Dom::itertext`] of `n` would hold, counted without copying them.
    pub fn itertext_len(&self, n: NodeId) -> usize {
        if self.el(n).comment {
            return 0;
        }
        let mut len = 0usize;
        let mut stack = vec![(n, true)];
        while let Some((m, entering)) = stack.pop() {
            if !entering || self.el(m).comment {
                len = len.saturating_add(self.tail(m).len());
                continue;
            }
            len = len.saturating_add(self.text(m).len());
            if m != n {
                stack.push((m, false));
            }
            stack.extend(self.children(m).iter().rev().map(|&c| (c, true)));
        }
        len
    }

    /// Appends `child`, which has no parent, as the last child of `parent`.
    fn attach(&mut self, parent: NodeId, child: NodeId) {
        let pos = self.el(parent).children.len();
        self.el_mut(parent).children.push(child);
        self.el_mut(child).parent = Some(parent);
        self.renumber(parent, pos);
    }

    /// Makes `child`, which has no parent, `parent`'s first child.
    fn attach_first(&mut self, parent: NodeId, child: NodeId) {
        self.el_mut(parent).children.insert(0, child);
        self.el_mut(child).parent = Some(parent);
        self.renumber(parent, 0);
    }

    /// Sets `pos` and `epos` for `parent`'s children from index `from` on.
    fn renumber(&mut self, parent: NodeId, from: usize) {
        let mut elements = match from.checked_sub(1) {
            Some(i) => {
                let before = self.el(self.el(parent).children[i]);
                before.epos + u32::from(!before.comment)
            }
            None => 0,
        };
        for i in from..self.el(parent).children.len() {
            let c = self.el(parent).children[i];
            let e = self.el_mut(c);
            e.pos = u32::try_from(i).unwrap_or(u32::MAX);
            e.epos = elements;
            elements = elements.saturating_add(u32::from(!e.comment));
        }
    }

    /// Detaches every child of `parent` (their tails go with them) and returns them.
    fn take_children(&mut self, parent: NodeId) -> Vec<NodeId> {
        let kids = std::mem::take(&mut self.el_mut(parent).children);
        for &c in &kids {
            self.el_mut(c).parent = None;
        }
        kids
    }

    /// Detaches `n` with its tail, as lxml's `remove` does (Calibre's own removals, not
    /// `remove_elem`).
    fn detach_with_tail(&mut self, n: NodeId) {
        self.el_mut(n).tail.clear();
        self.remove(n);
    }

    /// The number of nodes (elements and comments) the arena holds, removed ones included: one
    /// more than the largest [`NodeId`] index.
    pub(crate) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// [`Dom::node_count`] and every element's attributes: what the tree holds, counted
    /// against [`deckle_limits::MAX_BOOK_DOM_NODES`].
    pub(crate) fn held(&self) -> usize {
        self.nodes.len() + self.nodes.iter().map(|e| e.attrs.len()).sum::<usize>()
    }

    /// Appends `s` where text after `parent`'s last child goes: that child's tail, or
    /// `parent`'s text when it has no child.
    fn append_text(&mut self, parent: NodeId, s: &str) {
        match self.el(parent).children.last() {
            Some(&last) => self.el_mut(last).tail.push_str(s),
            None => self.el_mut(parent).text.push_str(s),
        }
    }

    fn is_xhtml(&self, n: NodeId, tag: &str) -> bool {
        self.tag(n) == tag && self.namespace(n) == Some(XHTML_NS)
    }
}
