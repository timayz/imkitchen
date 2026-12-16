.PHONY: start dev run migrate reset dev.all cluster.all www.dev www.run www.migrate admin.dev admin.run admin.migrate app.dev app.run app.migrate cert cert.install up stop down health ready lint fmt-check fmt test test.api.unit test.www test.admin test.app test.design tokens icons machete l10n mobile.ci check

# Traefik and the mail catcher, then the api: what a bare `make` runs.
start: up dev

# Optional local overrides for the api, ignored by git.
API_CONFIG := $(wildcard api/config/dev.local.toml)
API_ARGS := $(if $(API_CONFIG),--config $(API_CONFIG) )serve

API_MIGRATE_ARGS := $(if $(API_CONFIG),--config $(API_CONFIG) )migrate

# What www, admin and app open their connections to the local api with: for
# local use only.
DEV_WWW_TOKEN := local-dev-only-not-a-secret-www-0000
DEV_ADMIN_TOKEN := local-dev-only-not-a-secret-admin-0000
DEV_APP_TOKEN := local-dev-only-not-a-secret-app-0000
# What admin and app encrypt the cookies of their sessions under: fixed, so
# that a restart (each code change, under `topcoat dev`) does not sign
# everyone out. For local use only.
DEV_ADMIN_SESSION_KEY := local-dev-only-not-a-secret-admin-session-0000
DEV_APP_SESSION_KEY := local-dev-only-not-a-secret-app-session-0000

# The local api serves the sidecars (www, admin, app) on 4000, the node N of
# the local cluster on 400N. Set here rather than in a file so that
# `make dev`, `make www.dev`, `make admin.dev` and `make app.dev` agree
# without one.
API_SIDECARS_ENV = IMKITCHEN_API__SIDECARS__LISTEN=127.0.0.1:$(1) \
	IMKITCHEN_API__SIDECARS__TOKENS__WWW=$(DEV_WWW_TOKEN) \
	IMKITCHEN_API__SIDECARS__TOKENS__ADMIN=$(DEV_ADMIN_TOKEN) \
	IMKITCHEN_API__SIDECARS__TOKENS__APP=$(DEV_APP_TOKEN)

# The local addresses, as Traefik serves them (`make up`,
# .docker/traefik/dynamic.yaml): the main domain, which is www for a visitor
# and app for a browser that is signed in, and the one that is www whoever
# asks. www and app link to each other there.
DEV_MAIN_URL := https://imkitchen.localhost
DEV_ABOUT_URL := https://about.imkitchen.localhost

# www, admin and app each serve the assets bundled next to their executable,
# and a bundle replaces whatever its directory held: built into the one
# target/debug, the last of them to build would take the stylesheet of the
# others away. Each gets its executable in a directory of its own
# (target/www/debug), over the one build directory, so nothing is compiled
# twice.
OWN_TARGET = CARGO_BUILD_BUILD_DIR=$(CURDIR)/target CARGO_TARGET_DIR=$(CURDIR)/target/$(1)

# Optional local overrides for www, ignored by git. `topcoat dev` passes no
# arguments to the binary, so the config path travels through the environment
# and `serve` is the default subcommand. www follows the api on 4000:
# IMKITCHEN_WWW__API__EVENTS=127.0.0.1:4001 make www.dev follows a node of
# the local cluster.
WWW_CONFIG := $(wildcard www/config/dev.local.toml)
WWW_ENV := $(if $(WWW_CONFIG),IMKITCHEN_WWW_CONFIG=$(WWW_CONFIG) )IMKITCHEN_WWW__API__TOKEN=$(DEV_WWW_TOKEN) \
	IMKITCHEN_WWW__SERVER__URL=$(DEV_MAIN_URL) \
	IMKITCHEN_WWW__APP__WEB=$(DEV_MAIN_URL)/auth/sign-in \
	$(call OWN_TARGET,www)

# The same for admin: admin/config/dev.local.toml, IMKITCHEN_ADMIN_CONFIG and
# IMKITCHEN_ADMIN__API__EVENTS.
ADMIN_CONFIG := $(wildcard admin/config/dev.local.toml)
ADMIN_ENV := $(if $(ADMIN_CONFIG),IMKITCHEN_ADMIN_CONFIG=$(ADMIN_CONFIG) )IMKITCHEN_ADMIN__API__TOKEN=$(DEV_ADMIN_TOKEN) \
	IMKITCHEN_ADMIN__SESSION__KEY=$(DEV_ADMIN_SESSION_KEY) \
	$(call OWN_TARGET,admin)

# And for app: app/config/dev.local.toml, IMKITCHEN_APP_CONFIG and
# IMKITCHEN_APP__API__EVENTS.
APP_CONFIG := $(wildcard app/config/dev.local.toml)
APP_ENV := $(if $(APP_CONFIG),IMKITCHEN_APP_CONFIG=$(APP_CONFIG) )IMKITCHEN_APP__API__TOKEN=$(DEV_APP_TOKEN) \
	IMKITCHEN_APP__SESSION__KEY=$(DEV_APP_SESSION_KEY) \
	IMKITCHEN_APP__SERVER__URL=$(DEV_MAIN_URL) \
	IMKITCHEN_APP__WWW__URL=$(DEV_ABOUT_URL) \
	$(call OWN_TARGET,app)

# One node of the local three-node cluster (api/config/cluster.toml): node N
# serves HTTP on 300N, talks to the others on 700N (the store) and 710N (the
# pictures) and keeps its store and its pictures in data/nodeN.
CLUSTER_NODE_ENV = IMKITCHEN_API_CONFIG=api/config/cluster.toml \
	IMKITCHEN_API__CLUSTER__NODE_ID=$* \
	IMKITCHEN_API__SERVER__PORT=300$* \
	IMKITCHEN_API__DATABASE__PATH=data/node$*/imkitchen.db \
	IMKITCHEN_API__IMAGES__DIR=data/node$*/images \
	$(call API_SIDECARS_ENV,400$*)

# Run the api, restarting it on code changes
dev: migrate
	$(call API_SIDECARS_ENV,4000) cargo watch -w api -w aggregates -w Cargo.toml -x "run -p imkitchen-api -- $(API_ARGS)"

# Run the api, www, admin and app at once, each rebuilt and restarted on its
# changes as `make dev`, `make www.dev`, `make admin.dev` and `make app.dev`
# run them, their logs together in this terminal. Ctrl-C stops them all.
# Traefik in front of them is `make up`.
#
# `topcoat dev` reads its `r` key from the terminal when its output is one,
# which turns Ctrl-C into a key that only one of the three receives: the rest
# keeps running and the terminal no longer answers. Their output goes through
# a pipe here, so that none of them reads keys and Ctrl-C reaches them all.
dev.all:
	$(MAKE) -j4 dev www.dev admin.dev app.dev TOPCOAT_DEV_OUT='| cat'

# Run the api once
run: migrate
	$(call API_SIDECARS_ENV,4000) cargo run -p imkitchen-api -- $(API_ARGS)

# Create the api's store if needed and apply its pending migrations
migrate:
	cargo run -p imkitchen-api -- $(API_MIGRATE_ARGS)

# Run one node of the local cluster: make cluster.node0, cluster.node1,
# cluster.node2, each in its own terminal. Writes need two of the three up.
cluster.node%:
	$(CLUSTER_NODE_ENV) cargo run -p imkitchen-api -- migrate
	$(CLUSTER_NODE_ENV) cargo run -p imkitchen-api -- serve

# Run the three nodes of the local cluster at once
cluster.all:
	cargo build -p imkitchen-api
	$(MAKE) -j3 cluster.node0 cluster.node1 cluster.node2

# Run www at http://localhost:3010, which Traefik serves as
# https://imkitchen.localhost, against the local api (`make dev` in
# another terminal; www starts without it and catches up when it is there):
# builds, serves, rebuilds on change and reloads the page. `serve` does not
# migrate: the store is migrated once here.
www.dev: www.migrate
	$(WWW_ENV) topcoat dev -p imkitchen-www $(TOPCOAT_DEV_OUT)

# Run www once, with the assets it serves bundled next to its binary
www.run: www.migrate
	$(WWW_ENV) topcoat asset bundle -p imkitchen-www
	$(WWW_ENV) cargo run -p imkitchen-www

# Create www's store if needed and apply its pending migrations
www.migrate:
	$(WWW_ENV) cargo run -p imkitchen-www -- migrate

# Run admin at http://localhost:3020 against the local api, the way
# `make www.dev` runs www.
admin.dev: admin.migrate
	$(ADMIN_ENV) topcoat dev -p imkitchen-admin $(TOPCOAT_DEV_OUT)

# Run admin once, with the assets it serves bundled next to its binary
admin.run: admin.migrate
	$(ADMIN_ENV) topcoat asset bundle -p imkitchen-admin
	$(ADMIN_ENV) cargo run -p imkitchen-admin

# Create admin's store if needed and apply its pending migrations
admin.migrate:
	$(ADMIN_ENV) cargo run -p imkitchen-admin -- migrate

# Run app at http://localhost:3030 against the local api, the way
# `make www.dev` runs www. Traefik serves it as https://imkitchen.localhost
# to a browser that is signed in, and its /auth to anyone.
app.dev: app.migrate
	$(APP_ENV) topcoat dev -p imkitchen-app $(TOPCOAT_DEV_OUT)

# Run app once, with the assets it serves bundled next to its binary
app.run: app.migrate
	$(APP_ENV) topcoat asset bundle -p imkitchen-app
	$(APP_ENV) cargo run -p imkitchen-app

# Create app's store if needed and apply its pending migrations
app.migrate:
	$(APP_ENV) cargo run -p imkitchen-app -- migrate

# Start over with empty stores: deletes data/ (the api's events and pictures,
# the nodes of the local cluster, and what www, admin and app keep of them),
# then creates the four stores again. Stop what is running first. A store a
# dev.local.toml keeps elsewhere is not deleted.
reset:
	rm -rf data
	$(MAKE) migrate www.migrate admin.migrate app.migrate

# The certificate Traefik serves the local addresses with (.docker/traefik).
# `make cert.install` once makes the browser trust it.
cert:
	mkdir -p .docker/traefik/certs
	sudo mkcert -key-file .docker/traefik/certs/imkitchen.key -cert-file .docker/traefik/certs/imkitchen.crt traefik.localhost imkitchen.localhost '*.imkitchen.localhost'

cert.install:
	sudo mkcert -install

# Traefik in front of what runs on the host, and the mail catcher:
# https://imkitchen.localhost is www (`make www.dev`) for a visitor and app
# (`make app.dev`) for a browser that is signed in,
# https://about.imkitchen.localhost www whoever asks,
# https://admin.imkitchen.localhost admin (`make admin.dev`), and the api
# (`make dev`) both https://api.imkitchen.localhost and
# https://imkitchen.localhost/api.
up:
	DOCKER_GID=$$(getent group docker | cut -d: -f3) docker compose up -d --remove-orphans

stop:
	DOCKER_GID=$$(getent group docker | cut -d: -f3) docker compose stop

down:
	DOCKER_GID=$$(getent group docker | cut -d: -f3) docker compose down -v --rmi local --remove-orphans

# Ask the running api for its health (PORT=3100 make health)
health:
	curl -fsS http://localhost:$(or $(PORT),3000)/health

# Ask the running api whether its node takes writes (PORT=3001 make ready)
ready:
	curl -fsS http://localhost:$(or $(PORT),3000)/ready

# Run Clippy linter for code quality
lint:
	cargo clippy --workspace --all-targets --all-features -- -D warnings

# Check code formatting (fails if not formatted)
fmt-check:
	cargo fmt --all -- --check

# Auto-fix code formatting
fmt:
	cargo fmt --all

test:
	cargo test --workspace

# The same tests cut into the jobs CI runs side by side (.github/workflows/ci.yaml),
# one crate each, the api in several: its integration tests are most of the
# build. Every job compiles the api's library once, hence no more shards.
API_SHARDS := 3
API_TESTS := $(sort $(basename $(notdir $(wildcard api/tests/*.rs))))

# The unit tests and the doctests of the api and of the aggregates.
test.api.unit:
	cargo test -p imkitchen-aggregates -p imkitchen-api --lib --bins
	cargo test -p imkitchen-aggregates -p imkitchen-api --doc

# One shard of the api's integration tests: make test.api.0, test.api.1,
# test.api.2. A file of api/tests lands in a shard by its rank, so a new one
# is never left out.
test.api.%:
	cargo test -p imkitchen-api $(shell printf '%s\n' $(API_TESTS) | awk 'NR % $(API_SHARDS) == $* { printf "--test %s ", $$1 }')

test.www:
	cargo test -p imkitchen-www

test.admin:
	cargo test -p imkitchen-admin

test.app:
	cargo test -p imkitchen-app

# The design tokens: the files written from them are the ones in the
# repository, and the colours are legible enough (WCAG AA).
test.design:
	cargo test -p imkitchen-design --all-features

# Write again what is made from design/tokens.toml: the theme of www, admin
# and app, the tokens of the mobile app and the reference page
# (design/reference.html).
tokens:
	cargo run -p imkitchen-design

# Draw again what is made from design/icons/icon.svg: the icons a browser
# takes no drawing for, and the picture of a link to www
icons:
	design/icons/render.sh

# Check for unused dependencies
machete:
	cargo machete --with-metadata

# The sentences of www and app: a key a language lacks, one no page uses, an
# argument a page does not give.
l10n:
	topcoat l10n check -p imkitchen-www
	topcoat l10n check -p imkitchen-app

# Build the mobile app on GitHub (the Mobile workflow, by hand): the Android
# debug APK and the iOS simulator app (`ios-simulator-app`, the zip a service
# that streams a simulator takes), talking to production unless told
# otherwise. The branch has to be pushed: the run builds what GitHub has.
#   make mobile.ci
#   make mobile.ci MOBILE_REF=alpha MOBILE_API_URL=https://… MOBILE_WWW_URL=https://…
MOBILE_REF ?= $(shell git rev-parse --abbrev-ref HEAD)
MOBILE_API_URL ?= https://api.imkitchen.app
MOBILE_WWW_URL ?= https://about.imkitchen.app
mobile.ci:
	gh workflow run mobile.yaml --ref $(MOBILE_REF) -f api_url=$(MOBILE_API_URL) -f www_url=$(MOBILE_WWW_URL)
	@echo "Follow it with: gh run watch \$$(gh run list --workflow mobile.yaml --event workflow_dispatch -L 1 --json databaseId -q '.[0].databaseId')"

# Run all checks: format, lint, machete, the sentences and test (CI-ready)
check: fmt-check lint machete l10n test
	@echo "✓ All checks passed!"
