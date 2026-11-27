# The Ox logo

An aurochs head: the horns sweep out and curve up and in, the face is a single outline. The colours are the default theme's accent, `#5b4bc4`, and its dark-theme accent, `#9d8df7`.

| File | Use |
| --- | --- |
| `ox-mark.svg` | The mark on its own. It is purple on light backgrounds and switches to the lighter purple when the system is in dark mode. |
| `ox-mark-light.svg`, `ox-mark-dark.svg` | The same mark in one fixed colour, for places that ignore dark mode. |
| `ox-icon.svg` | A white mark on a purple rounded tile, used for the favicon and the app icons. |

`make icons` regenerates the favicon (`ui/public/ox.svg`), the user guide's favicon (`docs/theme/`) and the desktop app icons (`desktop/icons/`) from `ox-icon.svg`.
