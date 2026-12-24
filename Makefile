.DEFAULT_GOAL := check
.PHONY: build test cov check sync size actions ui serve clean purge

TOOL        := target/.cache/exert/bin/tool
TOOL_SRCS   := $(sort $(wildcard .exert/*.rs))
SHELL       := /usr/bin/env bash
.SHELLFLAGS := -eu -o pipefail -c
JQ          := $(shell command -v jq >/dev/null 2>&1 && echo "jq -c ." || echo "cat")

$(TOOL): $(TOOL_SRCS)
	@mkdir -p $(dir $(TOOL))
	@rustc --edition 2024 -O -D warnings --crate-name exert_tool .exert/main.rs -o $(TOOL)

build: $(TOOL)
	@$(TOOL) build

test: $(TOOL)
	@$(TOOL) test

cov: $(TOOL)
	@$(TOOL) cov | $(JQ)

size: $(TOOL)
	@$(TOOL) size --check | $(JQ)

sync: $(TOOL)
	@$(TOOL) sync --write | $(JQ)

actions: $(TOOL)
	@$(TOOL) actions | $(JQ)

check: $(TOOL)
	@$(TOOL) check | $(JQ)

clean: $(TOOL)
	@$(TOOL) clean

purge: $(TOOL)
	@$(TOOL) purge

UI_BUNDLE := target/.cache/exert/bundle/admin.min.html
UI_SRCS   := $(wildcard web/admin/*.html web/admin/src/*.css web/admin/src/*.js web/admin/src/panes/*.js examples/*/src/* examples/*/kit/* examples/*/*/src/* examples/*/*/rules/*.css examples/*/src/*.js examples/*/rules/*.jsonl)

$(UI_BUNDLE): $(UI_SRCS) $(TOOL)
	@$(TOOL) ui | $(JQ)

ui: $(UI_BUNDLE)

serve: $(UI_BUNDLE)
	@cargo build --profile release-fast --features mcp
	@./target/release-fast/exert serve --http $(if $(PORT),--port $(PORT),) $(ARGS)
