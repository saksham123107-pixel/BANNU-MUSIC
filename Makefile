# BANU MUSIC — common tasks
.PHONY: help run web test test-rust test-api test-ui build clean catalog audio stats

help:
	@echo "BANU MUSIC  (Windows PC + Android)"
	@echo "  make run         build + run the Rust engine on :8080"
	@echo "  make web         run the Node preview server on :3000 (no Rust needed)"
	@echo "  make pc          build the Windows release + a self-contained dist/"
	@echo "  make apk         build the Android debug APK (needs JDK 17 + Gradle)"
	@echo "  make test        rust + api + ui tests"
	@echo "  make catalog     regenerate data/catalog.json"
	@echo "  make audio       regenerate media/demo/*.wav"
	@echo "  make stats       hit the running server's latency endpoint"

run:
	cargo run --release -p banu-server -- --port 8080 --root .

web:
	node scripts/serve.mjs

build:
	cargo build --release --workspace

pc: build
	mkdir -p dist/BANU-MUSIC-windows
	cp target/release/banu-server dist/BANU-MUSIC-windows/
	cp -r web media data docs README.md dist/BANU-MUSIC-windows/

apk:
	cd android && gradle --no-daemon assembleDebug
	@echo "APK: android/app/build/outputs/apk/debug/app-debug.apk"

test: test-rust test-api test-ui

test-rust:
	cargo test --workspace

test-api:
	@node scripts/smoke.mjs http://127.0.0.1:3000

test-ui:
	npm install --no-audit --no-fund --silent
	node web/tests/uitest.mjs

catalog:
	python3 scripts/gen_catalog.py

audio:
	python3 scripts/gen_audio.py

stats:
	@curl -s localhost:8080/api/stats; echo

clean:
	cargo clean
	rm -rf node_modules dist
