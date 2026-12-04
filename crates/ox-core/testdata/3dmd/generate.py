"""Make golden.json: each case's source as the reference implementation renders it.

Ox's 3DMD renderer (src/depth.rs) is tested against this file. Run it with the reference
installed, at the version Ox follows:

    pip install "git+https://github.com/kjczarne/3dmd@1.0.0"
    python3 crates/ox-core/testdata/3dmd/generate.py

To add a case, add {"source": "..."} under a new name in golden.json and run this again. A
source's "\\r\\n" line endings are read as "\\n", as `threedmd render` reads a file.
"""

import json
import pathlib

from threedmd.parser import parse
from threedmd.renderer import render

path = pathlib.Path(__file__).with_name("golden.json")
cases = json.loads(path.read_text(encoding="utf-8"))
for case in cases.values():
    doc = parse(case["source"].replace("\r\n", "\n"))
    case["levels"] = doc.depth_levels()
    case["render"] = {str(d): render(doc, max_depth=d) for d in range(1, 7)}
path.write_text(json.dumps(cases, indent=1, ensure_ascii=False, sort_keys=True), encoding="utf-8")
