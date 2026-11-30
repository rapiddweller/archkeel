studio-ui-generate: browser-runtime-install
	$(UV) run --locked python tools/studio_ui.py

studio-ui-check: browser-runtime-install
	$(UV) run --locked python tools/studio_ui.py --check

# These installs also supply the pinned compiler for other browser builds.
browser-runtime-install:
	NODE_OPTIONS= NODE_PATH= npm ci --prefix tools/browser-runtime --ignore-scripts --workspaces=false --no-audit --no-fund
