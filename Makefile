.DEFAULT_GOAL := check
.PHONY: build test cov check sync size actions serve clean purge

TOOL        := target/.cache/exert/bin/tool
SHELL       := /usr/bin/env bash
.SHELLFLAGS := -eu -o pipefail -c
JQ          := $(shell command -v jq >/dev/null 2>&1 && echo "jq -c ." || echo "cat")

$(TOOL): scripts/tool.rs
	@mkdir -p $(dir $(TOOL))
	@rustc --edition 2024 -O scripts/tool.rs -o $(TOOL)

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

UI_BUNDLE := web/node_modules/.cache/exert/bundle/admin.min.html

$(UI_BUNDLE): web/admin/icons.js web/admin/index.html web/admin/index.css web/admin/index.js web/admin/src_highlight.js web/admin/src_graph.js $(TOOL)
	@$(TOOL) size --check >/dev/null

serve: $(UI_BUNDLE)
	@cargo build --profile release-fast --features mcp
	@./target/release-fast/exert serve --http $(if $(PORT),--port $(PORT),) $(ARGS)
