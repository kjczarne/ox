# Metadata on sections

A section of a note can have metadata of its own, as a note has frontmatter: a `meta` code block right under the heading, holding YAML.

````markdown
## Project meeting

```meta
startTime: "14:00"
endTime: "15:00"
attendees: ["[[Jane Doe]]", "[[Sam Lee]]"]
```

- Agreed to move the launch
- [ ] Send the new dates to Sam 📅 2027-01-14
````

With a start time, as here, the section is an event in the [calendar](calendar.md).

## The rules

- **Where it goes:** directly after the heading, with nothing but blank lines between. A `meta` block anywhere else is an ordinary code block, and gets a warning. A section has one at most.
- **What it covers:** the section, down to the next heading of the same level or a higher one.
- **Nothing is shared.** A subsection does not take its parent's keys, and a section's keys do not count as the note's.
- **Links and tags** in it count, as they do in frontmatter: the note it links to lists the section among its backlinks.
- **A short form:** attributes on the heading are read too, as text: `## Project meeting {startTime="14:00"}`. Where both have a key, the block wins.

The heading's text is never part of the metadata, so links to it keep working when a time in the block changes.

## In the editor

- **Live preview** shows the block as one quiet line under the heading. Put the cursor in it to see and change the YAML.
- **Keys and values are completed,** and mistakes underlined, as in frontmatter. A [schema](schemas.md) applies when the block names one: `kind: meeting`.
- **`section:edit-metadata`** goes to the block of the section the cursor is in, and makes one if there is none.

## Elsewhere

- **Exports** leave the block out, as they do frontmatter.
- **Agents** see it in the MCP tool `outline`.
- **In Obsidian** it is a small code block. Obsidian's properties and Bases do not see it.
- **Pandoc and Quarto** work on the file itself, so they print the block as code. This Lua filter drops it:

  ```lua
  -- meta.lua: pandoc --lua-filter meta.lua Note.md -o Note.pdf
  function Blocks(blocks)
    local out = pandoc.List()
    for _, b in ipairs(blocks) do
      local last = out[#out]
      local meta = b.t == "CodeBlock" and b.classes:includes("meta")
      if not (meta and last and last.t == "Header") then
        out:insert(b)
      end
    end
    return out
  end
  ```
