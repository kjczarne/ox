# Common tasks. `make` builds the UI and a release `ox` with the UI embedded.

.PHONY: all ui ox desktop android android-key test test-rust test-ui e2e dev docs docs-serve icons clean

all: ox

ui/node_modules: ui/package.json
	cd ui && npm install
	touch ui/node_modules

ui: ui/node_modules
	cd ui && npm run build

ox: ui
	cargo build --release
	@echo "Built target/release/ox. Run: target/release/ox ~/notes"

# Needs the WebKitGTK development packages on Linux (see docs/src/install.md).
desktop: ui
	cd desktop && cargo build --release
	@echo "Built desktop/target/release/ox-desktop. Run: desktop/target/release/ox-desktop ~/notes"

# Android (docs/src/android.md): the SDK, NDK and a JDK 21, by default in ~/.local/share.
# ANDROID_TARGET: aarch64 for a phone, x86_64 for the emulator. ANDROID_PROFILE=--debug for a
# debug build (signed with Android's debug key).
ANDROID_HOME ?= $(HOME)/.local/share/android-sdk
ANDROID_JAVA ?= $(HOME)/.local/share/jdk-21
ANDROID_TARGET ?= aarch64
ANDROID_PROFILE ?=
ANDROID_ENV = ANDROID_HOME=$(ANDROID_HOME) JAVA_HOME=$(ANDROID_JAVA) PATH=$(ANDROID_JAVA)/bin:$$PATH \
	NDK_HOME=$(ANDROID_HOME)/ndk/$$(ls $(ANDROID_HOME)/ndk | sort -V | tail -1)
ANDROID_KEY ?= $(HOME)/.config/ox/android-release.jks

android: ui
	cd desktop && $(ANDROID_ENV) cargo tauri android build --apk --target $(ANDROID_TARGET) $(ANDROID_PROFILE)
	@find desktop/gen/android/app/build/outputs/apk -name '*.apk' -newer desktop/Cargo.toml

# A signing key of your own for release builds, made once. Its password is random and kept in
# desktop/gen/android/keystore.properties, which git ignores.
android-key:
	@test ! -e $(ANDROID_KEY) || { echo "$(ANDROID_KEY) exists already"; exit 1; }
	mkdir -p $(dir $(ANDROID_KEY))
	pw=$$(head -c 24 /dev/urandom | base64 | tr -d '/+=') && \
	$(ANDROID_JAVA)/bin/keytool -genkeypair -keystore $(ANDROID_KEY) -alias ox -keyalg RSA -keysize 4096 \
		-validity 36500 -storepass "$$pw" -keypass "$$pw" -dname "CN=Ox" && \
	printf 'storeFile=%s\nkeyAlias=ox\npassword=%s\n' "$(ANDROID_KEY)" "$$pw" > desktop/gen/android/keystore.properties
	chmod 600 $(ANDROID_KEY) desktop/gen/android/keystore.properties
	@echo "Made $(ANDROID_KEY). Keep it: updates of the app must be signed with it."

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
	# Android's launcher icons, made by the Tauri CLI into a temporary folder.
	tmp=$$(mktemp -d) && magick -background none -density 1200 assets/logo/ox-icon.svg -resize 1024x1024 PNG32:$$tmp/ox.png && \
	cd desktop && cargo tauri icon $$tmp/ox.png -o $$tmp/out >/dev/null && \
	cp -r $$tmp/out/android/mipmap-* gen/android/app/src/main/res/ && \
	cp $$tmp/out/android/values/ic_launcher_background.xml gen/android/app/src/main/res/values/

# UI development with hot reload: run both, then open http://localhost:5173/#token=dev
dev:
	@echo "Run in two terminals:"
	@echo "  cargo run -- serve <vault> --port 7700 --token dev"
	@echo "  cd ui && npm run dev"

clean:
	cargo clean
	rm -rf ui/dist desktop/target
