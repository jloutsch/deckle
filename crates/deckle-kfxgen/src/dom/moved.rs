// SPDX-License-Identifier: GPL-3.0-only
//! Nodes moved for one extraction ([`super::Dom::move_first`]). kfxgen cbdec7b moves a
//! paragraph's floated initial into the line-wide box after it (`_initial_into_box`, #855) and
//! puts it back once the file is walked. The walk and the style resolver share the tree, so a
//! move is a view over it: the moved node's parent, place and tail, and the child nodes of the
//! two elements it moves between, as the moved tree has them.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use super::NodeId;

/// One move: `node`, a child of `from`, made the first child of `into`.
#[derive(Debug, Clone)]
pub(super) struct Moved {
    pub(super) node: NodeId,
    pub(super) from: NodeId,
    pub(super) into: NodeId,
    /// `node`'s index among `from`'s child nodes.
    pub(super) pos: u32,
    /// `from`'s child nodes without `node`, and `into`'s with `node` first.
    pub(super) from_children: Box<[NodeId]>,
    pub(super) into_children: Box<[NodeId]>,
    /// `node`'s tail in `into`.
    pub(super) tail: String,
}

/// What a node is in a move under way, and the move's index in [`Moves`].
#[derive(Debug, Clone, Copy)]
pub(super) enum Role {
    Node(usize),
    From(usize),
    Into(usize),
}

/// How many chunks [`Moves`] has: chunk `k` holds `2^k` moves.
const CHUNKS: usize = 32;

/// Every move made, each kept where it is until the tree is dropped (chunk `k` holds `2^k`),
/// so the child nodes it gives stay borrowed from the tree; and the moves under way.
#[derive(Debug, Clone, Default)]
pub(super) struct Moves {
    chunks: [OnceCell<Box<[OnceCell<Moved>]>>; CHUNKS],
    made: Cell<usize>,
    roles: RefCell<HashMap<NodeId, Role>>,
    /// Whether a move is under way: the tree's readers look no further when none is.
    any: Cell<bool>,
}

/// Move `i`'s chunk and its place in it.
fn slot(i: usize) -> (usize, usize) {
    let k = (i + 1).ilog2() as usize;
    (k, i + 1 - (1 << k))
}

impl Moves {
    /// What `n` is in a move under way.
    pub(super) fn role(&self, n: NodeId) -> Option<Role> {
        if !self.any.get() {
            return None;
        }
        self.roles.borrow().get(&n).copied()
    }

    /// Move `i`.
    pub(super) fn get(&self, i: usize) -> Option<&Moved> {
        let (k, at) = slot(i);
        self.chunks.get(k)?.get()?.get(at)?.get()
    }

    /// Puts `m` under way. False, and nothing done, when one of its three nodes is in a move
    /// under way already, or past the `2^32 - 1` moves the store holds.
    pub(super) fn start(&self, m: Moved) -> bool {
        let mut roles = self.roles.borrow_mut();
        if [m.node, m.from, m.into]
            .iter()
            .any(|n| roles.contains_key(n))
        {
            return false;
        }
        let i = self.made.get();
        let (k, at) = slot(i);
        let Some(chunk) = self.chunks.get(k) else {
            return false;
        };
        let chunk = chunk.get_or_init(|| (0..1usize << k).map(|_| OnceCell::new()).collect());
        let (node, from, into) = (m.node, m.from, m.into);
        if chunk.get(at).is_none_or(|cell| cell.set(m).is_err()) {
            return false;
        }
        self.made.set(i + 1);
        roles.insert(node, Role::Node(i));
        roles.insert(from, Role::From(i));
        roles.insert(into, Role::Into(i));
        self.any.set(true);
        true
    }

    /// Ends the move under way of `node`, if there is one.
    pub(super) fn end(&self, node: NodeId) {
        let Some(Role::Node(i)) = self.role(node) else {
            return;
        };
        let Some(m) = self.get(i) else {
            return;
        };
        let mut roles = self.roles.borrow_mut();
        for n in [m.node, m.from, m.into] {
            roles.remove(&n);
        }
        self.any.set(!roles.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_move_has_a_slot_of_its_own() {
        let slots: Vec<_> = (0..8).map(slot).collect();
        assert_eq!(
            slots,
            [
                (0, 0),
                (1, 0),
                (1, 1),
                (2, 0),
                (2, 1),
                (2, 2),
                (2, 3),
                (3, 0)
            ]
        );
        assert_eq!(slot(usize::pow(2, 32) - 2), (31, usize::pow(2, 31) - 1));
    }

    /// Each node's parent, children, place, text and tail, in document order.
    fn shape(dom: &crate::dom::Dom) -> Vec<String> {
        dom.descendants()
            .map(|n| {
                let kids: Vec<_> = (dom.children(n).iter()).map(|&c| dom.tag(c)).collect();
                format!(
                    "{} in {:?} at {}/{} {:?} of {} elements: {kids:?} {:?} {:?} prev {:?} next {:?}",
                    dom.tag(n),
                    dom.parent(n).map(|p| dom.tag(p)),
                    dom.index_in_parent(n),
                    dom.node_index(n),
                    dom.path(n),
                    dom.element_count(n),
                    dom.text(n),
                    dom.tail(n),
                    dom.prev_sibling(n).map(|p| dom.tag(p)),
                    dom.next_sibling(n).map(|p| dom.tag(p)),
                )
            })
            .collect()
    }

    /// A move is seen by every reader of the tree as lxml would have it, and put back leaves
    /// the tree as it was; a second move of a node in one is refused.
    #[test]
    fn a_move_is_seen_whole_and_put_back() {
        let dom = crate::dom::parse(
            b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>\
              <s>O</s> <code>nce<b>x</b></code><i>z</i></p></body></html>",
        )
        .unwrap();
        let find = |tag: &str| dom.descendants().find(|&n| dom.tag(n) == tag).unwrap();
        let (p, cap, code, i) = (find("p"), find("s"), find("code"), find("i"));
        let before = shape(&dom);
        assert!(dom.move_first(cap, code, " nce".into()));
        assert!(!dom.move_first(cap, i, String::new()));
        assert!(!dom.move_first(i, code, String::new()));
        assert_eq!(dom.parent(cap), Some(code));
        let tags = |n| {
            (dom.children(n).iter())
                .map(|&c| dom.tag(c))
                .collect::<Vec<_>>()
        };
        assert_eq!(tags(p), ["code", "i"]);
        assert_eq!(tags(code), ["s", "b"]);
        assert_eq!((dom.text(code), dom.tail(cap)), ("", " nce"));
        assert_eq!(dom.next_sibling(cap), Some(find("b")));
        assert_eq!(dom.prev_sibling(code), None);
        assert_eq!((dom.index_in_parent(i), dom.node_index(i)), (1, 1));
        assert_eq!(
            (dom.index_in_parent(cap), dom.node_index(find("b"))),
            (0, 1)
        );
        assert_eq!(dom.itertext(p), "O ncexz");
        assert_eq!(dom.subtree(code).count(), 3);
        assert!(dom.ancestors(cap).any(|a| a == code));
        dom.put_back(cap);
        assert_eq!(shape(&dom), before);
        // Only an element moves, and only into one.
        let dom = crate::dom::parse(
            b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p><!-- c --><s>O</s>\
              <code>nce</code></p></body></html>",
        )
        .unwrap();
        let find = |tag: &str| dom.descendants().find(|&n| dom.tag(n) == tag).unwrap();
        let (p, cap, code) = (find("p"), find("s"), find("code"));
        let comment = dom.children(p)[0];
        assert!(dom.is_comment(comment));
        let before = shape(&dom);
        assert!(!dom.move_first(comment, code, String::new()));
        assert!(!dom.move_first(cap, comment, String::new()));
        assert_eq!(shape(&dom), before);
    }
}
