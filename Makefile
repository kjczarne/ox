# Common tasks. `make` builds the UI and a release `ox` with the UI embedded.

.PHONY: all ui ox desktop android android-key plugins check-builds test test-rust test-ui e2e dev skill docs docs-serve icons clean

all: ox

ui/node_modules: ui/package.json
	cd ui && npm install
	touch ui/node_modules

ui: ui/node_modules
	cd ui && npm run build

# The plugins a build holds (docs/src/install.md): all of them, or
#   make desktop WITHOUT="github team"    all but these
#   make desktop ONLY="templates export"  these alone
# or the choice kept in ox-build.toml. For `make ox`, `make desktop` and `make android`.
WITHOUT ?=
ONLY ?=
# STRIP=none keeps the names of functions in the program, for the backtrace of a crash.
STRIP ?= symbols
CHOICE = OX_BUILD=1 OX_WITHOUT="$(WITHOUT)" OX_ONLY="$(ONLY)"
CHOSEN_UI = $(CHOICE) node ui/plugins.mjs check && cd ui && $(CHOICE) npm run build
LEFT_OUT = left=$$($(CHOICE) node ui/plugins.mjs left-out) && export OX_LEFT_OUT="$$left" CARGO_PROFILE_RELEASE_STRIP=$(STRIP)
SAY_LEFT_OUT = test -z "$$left" || echo "Left out: $$left"

plugins:
	@$(CHOICE) node ui/plugins.mjs list

ox: ui/node_modules
	$(CHOSEN_UI)
	@$(LEFT_OUT) && features=$$($(CHOICE) node ui/plugins.mjs features ox-cli/) && \
	cargo build --release -p ox-cli -p ox-logbook --no-default-features --features "$$features" && $(SAY_LEFT_OUT)
	@ls -lh target/release/ox | awk '{print "Size: " $$5}'
	@echo "Built target/release/ox. Run: target/release/ox ~/notes"

# Needs the WebKitGTK development packages on Linux (see docs/src/install.md).
desktop: ui/node_modules
	$(CHOSEN_UI)
	@$(LEFT_OUT) && features=$$($(CHOICE) node ui/plugins.mjs features) && \
	(cd desktop && cargo build --release --no-default-features --features "custom-protocol,$$features") && $(SAY_LEFT_OUT)
	@ls -lh desktop/target/release/ox-desktop | awk '{print "Size: " $$5}'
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
# The signing key, with its password in keystore.properties beside it: outside the repository, so
# that a new clone finds both again. The build reads the password through a link.
ANDROID_KEY ?= $(HOME)/ox-signing/android-release.jks
ANDROID_PW = $(dir $(ANDROID_KEY))keystore.properties
ANDROID_PW_LINK = desktop/gen/android/keystore.properties

android: ui/node_modules
	@if [ ! -e $(ANDROID_PW_LINK) ] && [ -e "$(ANDROID_PW)" ]; then ln -sfn "$(ANDROID_PW)" $(ANDROID_PW_LINK); fi
	@case "$(ANDROID_PROFILE)" in *--debug*) ;; *) test -e $(ANDROID_PW_LINK) || { \
		echo "No signing key: a phone does not install an unsigned release. Run \`make android-key\` once,"; \
		echo "or put your key and its keystore.properties back in $(dir $(ANDROID_KEY)) (docs/src/android.md)."; exit 1; };; esac
	$(CHOSEN_UI)
	@$(LEFT_OUT) && features=$$($(CHOICE) node ui/plugins.mjs features) && \
	(cd desktop && $(ANDROID_ENV) cargo tauri android build --apk --target $(ANDROID_TARGET) $(ANDROID_PROFILE) \
		--features "custom-protocol,$$features" -- --no-default-features) && $(SAY_LEFT_OUT)
	@find desktop/gen/android/app/build/outputs/apk -name '*.apk' -newer desktop/Cargo.toml

# A signing key of your own for release builds, made once, with a random password in
# keystore.properties beside it. Git ignores the link to that in desktop/gen/android.
android-key:
	@for f in "$(ANDROID_KEY)" "$(ANDROID_PW)" $(ANDROID_PW_LINK); do \
		test ! -e "$$f" || { echo "$$f exists already"; exit 1; }; done
	@umask 077 && mkdir -p "$(dir $(ANDROID_KEY))" && \
	export OX_KEY_PW=$$(head -c 24 /dev/urandom | base64 | tr -d '/+=') && \
	$(ANDROID_JAVA)/bin/keytool -genkeypair -keystore "$(ANDROID_KEY)" -alias ox -keyalg RSA -keysize 4096 \
		-validity 36500 -storepass:env OX_KEY_PW -keypass:env OX_KEY_PW -dname "CN=Ox" && \
	printf 'storeFile=%s\nkeyAlias=ox\npassword=%s\n' "$(ANDROID_KEY)" "$$OX_KEY_PW" > "$(ANDROID_PW)" && \
	ln -sfn "$(ANDROID_PW)" $(ANDROID_PW_LINK)
	@echo "Made $(ANDROID_KEY) and its password in $(ANDROID_PW)."
	@echo "Back up both: updates of the app must be signed with this key."

test: test-rust test-ui e2e

test-rust:
	cargo test

test-ui: ui/node_modules
	cd ui && npm run check && npm test

# End-to-end: drives the built UI in headless Chrome against a throwaway vault.
e2e: ui
	cargo build
	cd ui && npm run e2e

# Every lighter build that differs in kind: the UI with each plugin left out alone, the core with
# each of its plugin features off alone, and both with nothing at all.
check-builds: ui/node_modules
	cd ui && node test/builds.mjs
	for f in $$(node ui/plugins.mjs features | tr , ' '); do \
		rest=$$(node ui/plugins.mjs features | tr , '\n' | grep -vx $$f | paste -sd,) && echo "The core without $$f" && \
		cargo clippy -q -p ox-core --no-default-features --features "desktop,$$rest" -- -D warnings || exit 1; done
	cargo clippy -q -p ox-cli --no-default-features -- -D warnings
	cargo clippy -q -p ox-core --no-default-features -- -D warnings
	cargo build -q -p ox-cli --no-default-features --target-dir target/light
	cd ui && node test/e2e-light.mjs

# User guide (docs/src, mdBook) as HTML in target/docs. Uses mdbook from PATH, or installs
# a pinned copy into .tools/ (no system-wide install).
MDBOOK_VERSION := 0.5.4
MDBOOK := $(shell command -v mdbook 2>/dev/null || echo .tools/bin/mdbook)

.tools/bin/mdbook:
	cargo install mdbook --version $(MDBOOK_VERSION) --locked --root .tools

# The skill for writing plugins (skills/ox-plugin): its copies of the standard, types and schema.
skill:
	cp standard/plugin/LICENSE skills/ox-plugin/LICENSE
	cp standard/plugin/LICENSE examples/plugins/LICENSE
	cp docs/src/plugin-standard.md skills/ox-plugin/references/standard.md
	cp standard/plugin/ox-plugin.d.ts standard/plugin/plugin.schema.json skills/ox-plugin/references/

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
