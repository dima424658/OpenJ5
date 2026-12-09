PYTHON ?= python3
CARGO ?= cargo
BOOTSTRAP_DIR ?= ../target/bootstrap
DESKTOP_TARGET_DIR ?= $(or $(CARGO_TARGET_DIR),../target)
DESKTOP_APP_DIR ?= $(DESKTOP_TARGET_DIR)/OpenJ5.app
BOOTSTRAP_FRAMES := $(BOOTSTRAP_DIR)/combi-bootstrap-c-frames.bin
BOOTSTRAP_SOURCES := bootstrap/build_c.py \
                     bootstrap/c509/bootstrap.c bootstrap/c509/bootstrap.h

.PHONY: all desktop desktop-app bootstrap test
.DELETE_ON_ERROR:

all: bootstrap
	JANVAR_BOOTSTRAP_FRAMES="$(abspath $(BOOTSTRAP_FRAMES))" $(CARGO) build --locked --release -p janvar-flash-cli

desktop: bootstrap
	JANVAR_BOOTSTRAP_FRAMES="$(abspath $(BOOTSTRAP_FRAMES))" $(CARGO) build --locked --release -p janvar-editor-desktop --target-dir "$(DESKTOP_TARGET_DIR)"

desktop-app: desktop
	install -d "$(DESKTOP_APP_DIR)/Contents/MacOS"
	install -m 755 "$(DESKTOP_TARGET_DIR)/release/janvar-editor" "$(DESKTOP_APP_DIR)/Contents/MacOS/janvar-editor"
	install -m 644 ../desktop/Info.plist "$(DESKTOP_APP_DIR)/Contents/Info.plist"

bootstrap: $(BOOTSTRAP_FRAMES)

$(BOOTSTRAP_FRAMES): $(BOOTSTRAP_SOURCES)
	mkdir -p "$(BOOTSTRAP_DIR)"
	$(PYTHON) bootstrap/build_c.py "$(BOOTSTRAP_DIR)/bootstrap-c.ihx" --frames "$@"

test: bootstrap
	JANVAR_BOOTSTRAP_FRAMES="$(abspath $(BOOTSTRAP_FRAMES))" $(CARGO) test --locked -p janvar-flash -p janvar-flash-cli
