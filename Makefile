.PHONY: help prereqs install-prereqs preview-prereqs release
help:
	@echo "prereqs doctor dev dev-web build build-ui build-cli test package release clean"

ifneq ($(filter Windows_NT Windows%,$(OS) $(MAKE_HOST)),)
setup = powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/install-prereqs.ps1
preview = -Preview
else
setup = bash scripts/install-prereqs.sh
preview = --preview
endif

preview-prereqs:
	$(setup) $(preview)

install-prereqs: prereqs
prereqs:
	$(setup)

.PHONY: doctor dev dev-web build build-ui build-cli test package clean
doctor:
	node desktop/package.mjs doctor
dev:
	npm --prefix desktop run tauri -- dev
dev-web:
	desktop/node_modules/.bin/vite web --host 127.0.0.1
build: build-cli build-ui
build-ui:
	npm --prefix desktop run tauri -- build --no-bundle -- --locked
build-cli:
	cargo +stable build --locked --release --bin bevaudio
test:
	npm --prefix desktop run build
	cargo +stable test --workspace --locked -- --test-threads=1
	node --check web/app.js
	node --check web/sw.js
package:
	node desktop/package.mjs package
release: test package
clean:
	cargo +stable clean
	node -e "for(const path of ['desktop/dist','desktop/src-tauri/binaries','dist']) require('node:fs').rmSync(path,{recursive:true,force:true})"
