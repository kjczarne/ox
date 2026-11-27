# Tags and the tag registry

Tags come from `#inline` tags in the text and from the frontmatter `tags` list. They nest: `#todo/later/moving` sits under `#todo/later`, which sits under `#todo`, and searches or queries for a tag include the tags under it.

## The tag registry

The tag registry, `.ox/tags.yaml`, lists the tags you mean to use, with a description for each:

```yaml
todo: Things to do
todo/later: Put off until later
todo/learning: Courses and reading
lab: Research group
lab/seminar: Seminar notes
```

With a registry:

- typing `#` and a letter offers the registered tags first, with their descriptions, then the other tags in use, most used first;
- a tag whose top-level part (`nonsense` in `#nonsense/x`) is not in the registry is underlined with a warning, in the text and in the frontmatter, and appears in the [problems list](schemas.md#problems).

Without `.ox/tags.yaml` there are no warnings; completion still offers the tags in use.

Only the top level is checked: once `todo` is registered, `#todo/anything` is fine. Tags match regardless of case. A plain list works too:

```yaml
- todo
- lab
```

## Starting a registry

`tags:init-registry` (or Settings → Tags and schemas → **Create**) writes `.ox/tags.yaml` from the tags you already use: every top-level tag, and the tags under it used in at least three notes, with their counts as comments. Delete what you do not want, add descriptions, and save; Ox picks up the change at once. It never overwrites an existing registry.
