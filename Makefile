.PHONY: build_web build_desktop run_web run_desktop produce_appimage produce_dmg clean clean_desktop_cache check run_tests

APPIMAGE_OUT_DIR ?= dist
DMG_OUT_DIR ?= dist

build_web:
	dx build --fullstack true @client --web --no-default-features --features web @server --server --no-default-features --features server

build_desktop:
	dx build --desktop --no-default-features --features desktop --fullstack false

run_web:
	dx serve --fullstack true @client --web --no-default-features --features web @server --server --no-default-features --features server

run_desktop:
	dx serve --desktop --no-default-features --features desktop --fullstack false

produce_appimage:
	@if [ "$$(uname -s)" != "Linux" ]; then \
		echo "produce_appimage must run on Linux; Dioxus desktop bundles are native-platform builds."; \
		exit 1; \
	fi
	dx bundle --desktop --release --no-default-features --features desktop --fullstack false --package-types appimage --out-dir "$(APPIMAGE_OUT_DIR)"

produce_dmg:
	@if [ "$$(uname -s)" != "Darwin" ]; then \
		echo "produce_dmg must run on macOS; Dioxus desktop bundles are native-platform builds."; \
		exit 1; \
	fi
	dx bundle --desktop --release --no-default-features --features desktop --fullstack false --package-types dmg --out-dir "$(DMG_OUT_DIR)"

clean:
	cargo clean
	rm -rf -- "$(CURDIR)/dist"

clean_desktop_cache:
	cargo run --quiet --no-default-features --features desktop -- --purge-desktop-cache

check:
	cargo fmt --all -- --check
	cargo test --all-features
	cargo clippy --all-targets --all-features -- -D warnings

run_tests:
	$(MAKE) check
	$(MAKE) build_desktop
	$(MAKE) build_web
