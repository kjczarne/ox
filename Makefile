# Common tasks. `make` builds the UI and a release `ox` with the UI embedded.

.PHONY: all ui ox desktop test test-rust test-ui e2e dev docs docs-serve icons clean

all: ox

ui/node_modules: ui/package.json
	cd ui && npm install
	touch ui/node_modules

ui: ui/node_modules
	cd ui && npm run build

ox: ui
	cargo build --release
	@echo "Built target/release/ox. Run: target/release/ox ~/notes"

# Needs the WebKitGTK development packages on Linux (see README).
desktop: ui
	cd desktop && cargo build --release
	@echo "Built desktop/target/release/ox-desktop. Run: desktop/target/release/ox-desktop ~/notes"

test: test-rust test-ui e2e

test-rust:
	cargo test

test-ui: ui/node_modules
	cd ui && npm run check && npm test

# End-to-end: drives the built UI in headless Chrome against a throwaway vault.
e2e: ui
	cargo build
	cd ui && npm run e2e

# User guide (docs/src, mdBook) as HTML in target/docs. Uses mdbook from PATH, or installs
# a pinned copy into .tools/ (no system-wide install).
MDBOOK_VERSION := 0.5.4
MDBOOK := $(shell command -v mdbook 2>/dev/null || echo .tools/bin/mdbook)

.tools/bin/mdbook:
	cargo install mdbook --version $(MDBOOK_VERSION) --locked --root .tools

docs: $(MDBOOK)
	$(MDBOOK) build docs
	@echo "Built target/docs/index.html"

# The guide with live reload at http://localhost:3000
docs-serve: $(MDBOOK)
	$(MDBOOK) serve docs --open

# The favicon, the app icons and the guide's logo, from the logo in assets/logo (needs ImageMagick with SVG support).
icons:
	cp assets/logo/ox-icon.svg ui/public/ox.svg
	cp assets/logo/ox-icon.svg docs/theme/favicon.svg
	cp assets/logo/ox-mark-light.svg docs/src/images/ox-mark-light.svg
	cp assets/logo/ox-mark-dark.svg docs/src/images/ox-mark-dark.svg
	magick -background none -density 1200 assets/logo/ox-icon.svg -resize 32x32 PNG32:desktop/icons/32x32.png
	magick -background none -density 1200 assets/logo/ox-icon.svg -resize 128x128 PNG32:desktop/icons/128x128.png
	magick -background none -density 1200 assets/logo/ox-icon.svg -resize 512x512 PNG32:desktop/icons/icon.png
	magick -background none -density 1200 assets/logo/ox-icon.svg -resize 64x64 PNG32:docs/theme/favicon.png

# UI development with hot reload: run both, then open http://localhost:5173/#token=dev
dev:
	@echo "Run in two terminals:"
	@echo "  cargo run -- serve <vault> --port 7700 --token dev"
	@echo "  cd ui && npm run dev"

clean:
	cargo clean
	rm -rf ui/dist desktop/target
