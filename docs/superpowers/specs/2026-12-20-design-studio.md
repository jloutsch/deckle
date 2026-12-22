# Newspaper design studio

Daily → Design studio styles the selected paper. The one-issue layout editor still
owns headline text, order and story placement. Opening the studio shows an offline
specimen. Live preview explicitly loads real sources once and reuses them for changes.

Start with Broadsheet, Morning Brief, Sunday Review, Financial or Local. Each is a
starting combination of settings. Customize the bundled masthead or inherit the
paper face, serif or sans typography, density, headline columns, separator rules
and story photo treatment. Save through Daily’s per-paper queue in digest.toml.
Sunday follows the regular design unless given a separate one. The issue date picks
the design. Allow copying the regular style back and resetting to the original.

Use the resolved design in the EPUB and its proof, with a bundled title face, real
column counts and accessible large print. PDF and cover keep native layouts with
the selected masthead. PDF honors density and photo treatment. Preserve the old
output by default. Store the resolved style with locked content. Never load a
new font path from studio inputs or overwrite the existing paper font.

Check default compatibility, Sunday selection, saved settings, preview and EPUB
agreement, lock persistence, both builds, translations and narrow and desktop UI.
