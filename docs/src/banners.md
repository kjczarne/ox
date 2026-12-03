# Banners

A banner is an image across the top of a note, from one edge of the editor to the other. Ox reads the frontmatter that Obsidian's Banners plugin writes, so a note with a banner in Obsidian has the same banner in Ox, and the other way round:

```yaml
---
banner: "![[Wojciech_Kossak_-_Bitwa_pod_Zielencami_1891.jpg]]"
banner_y: 0.5
---
```

The image is scaled to fill the banner and cropped to fit it. `banner_y` says which part of the image shows: `0` is its top, `1` its bottom, `0.5` the middle.

## The frontmatter

| Key | Meaning |
| --- | --- |
| `banner` | The image: a link to an image in the vault (`"![[name.jpg]]"`, `"[[Images/name.jpg]]"`), a path from the vault's folder (`Images/name.jpg`), or an `https://` address. Put a link in quotes: YAML reads an unquoted `[[` as a list. |
| `banner_y` | Where the crop sits from top to bottom, `0` to `1` (default `0.5`) |
| `banner_x` | Where it sits from left to right, for an image wider than the banner (default `0.5`) |
| `banner_icon` | An emoji (or a few letters) shown across the banner's lower edge |
| `banner_lock` | `true`: dragging does not move the image |

The Banners plugin's *frontmatter field* setting changes `banner` to another key, and the others with it (`cover`, `cover_y` and so on). Ox reads that setting too.

## Moving the crop

Drag the image up or down, or left and right if it is wider than the banner. The image follows the pointer, and when you let go Ox writes `banner_y` (or `banner_x`) into the frontmatter, changing only that line. Undo (Ctrl+Z, or `u` in Vim) moves it back.

- If the plugin's **Drag to move with** option names a key, hold it while dragging.
- A banner with `banner_lock: true` does not move; `banners:toggle-lock` locks and unlocks it.
- On a touch screen a swipe scrolls the note instead of moving the image. Change `banner_y` in the frontmatter to move it there.

## Commands

| ID | Does |
| --- | --- |
| `banners:add` | Pick an image from the vault for the note's banner, or type an image's `https://` address and press Enter. It replaces the banner the note has. |
| `banners:remove` | Take out every banner key, and the frontmatter too if nothing else is left in it |
| `banners:toggle-lock` | Lock or unlock the banner's position |

## Where banners show

Banners show in a note's own tab, in live preview. Source view (Ctrl+E) shows the frontmatter as text, without the banner. Banners do not show in `![[note]]` embeds or in exports.

A link to a missing image shows the banner's frame with a message saying which image is missing.

## Options

Settings → **Banners**, or `[plugins.banners]` in `.ox/config.toml` (see the [configuration reference](config.md#plugins)):

- **Height:** how tall banners are, in pixels (default 250). On a small window a banner takes at most 45% of its height.
- **Style:** *Solid*, or *Gradient*, where the image fades into the page at the bottom.
- **Frontmatter key:** the key naming the image (default `banner`).
- **Drag to move with:** nothing, Shift, Ctrl or Alt.

If the vault has settings from Obsidian's Banners plugin, Ox starts from its height, style, frontmatter field and drag modifier.
