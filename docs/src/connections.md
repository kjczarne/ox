# Backlinks, graph and tags

The right sidebar shows what connects to the active note. `backlinks:focus`, `graph:focus` and `tags:focus` open each tab.

## Backlinks

**Linked mentions** lists the notes that link to this one, with each linking line; click a line to open the note there, or middle-click it for a new tab. **Unlinked mentions** (shown on request) lists notes that contain the note's name or an alias without linking it.

Links in the frontmatter have their key as their type ([Links in the frontmatter](links.md#links-in-the-frontmatter)). When some links to the note are typed, the list is grouped: *In the text* for links in the body, then a group for each key, such as *derived_from* or *related*. A note that links in more than one way is under each.

## Local graph

The **Graph** tab draws the note, the notes it links to and the notes that link to it, to a depth you choose (up to 3). You can limit it to a tag or folder and show links to notes that do not exist yet. To follow only some kinds of link, type their types into **link types**: frontmatter keys, and `body` for links in the text. `derived_from produced_by`, for instance, draws a sample's lineage and leaves out everything else. Click a node to open the note (middle-click for a new tab), drag nodes to arrange them, and scroll to zoom.

## Tags

The **Tags** tab shows every tag as a tree (`#todo` contains `#todo/later`), with the number of notes under each. Click a tag to search for it.

Tags come from `#inline` tags and from the frontmatter `tags` list. A search or query for a parent tag includes its children. To declare the tags you mean to use, see [Tags and the tag registry](tags.md).
