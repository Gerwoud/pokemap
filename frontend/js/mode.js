// How this page gets its data. Served by the Better Town Map server (backend/server.py), /api is the server.
// The static site (tools/build_site.py) replaces this file with POKEMAP_STATIC = true: the visitor
// chooses their own game files and Python runs in the browser (js/byo/), with nothing uploaded.
"use strict";
window.POKEMAP_STATIC = false;
