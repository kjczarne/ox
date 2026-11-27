# Common tasks. `make` builds the UI and a release `ox` with the UI embedded.

.PHONY: all ui ox desktop test test-rust test-ui e2e dev clean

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

# UI development with hot reload: run both, then open http://localhost:5173/#token=dev
dev:
	@echo "Run in two terminals:"
	@echo "  cargo run -- serve <vault> --port 7700 --token dev"
	@echo "  cd ui && npm run dev"

clean:
	cargo clean
	rm -rf ui/dist desktop/target
