SERVICE  := daylimiter
UNIT_DIR := $(HOME)/.config/systemd/user

.PHONY: install uninstall restart logs status test check

## Compile, installe le binaire et active le service utilisateur.
install:
	cargo install --path crates/server --locked
	install -Dm644 contrib/$(SERVICE).service $(UNIT_DIR)/$(SERVICE).service
	systemctl --user daemon-reload
	systemctl --user enable $(SERVICE)
	systemctl --user restart $(SERVICE)

## Retire service et binaire. Le fichier de données est conservé.
uninstall:
	-systemctl --user disable --now $(SERVICE)
	rm -f $(UNIT_DIR)/$(SERVICE).service
	systemctl --user daemon-reload
	-cargo uninstall daylimiter-server

restart:
	systemctl --user restart $(SERVICE)

logs:
	journalctl --user -u $(SERVICE) -f

status:
	systemctl --user status $(SERVICE)

test:
	cargo test --workspace
	node --test crates/server/assets/app.test.js

check:
	cargo fmt --check
	cargo clippy --workspace --all-targets -- -D warnings
