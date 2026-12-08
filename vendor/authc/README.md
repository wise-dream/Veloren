# authc (patched)

The login client of the game: `authc` from
[gitlab.com/veloren/auth](https://gitlab.com/veloren/auth) at commit
`ae0e16783a9f9041951296885f082308e155db79`, the revision `client/Cargo.toml` asks for. The root
`Cargo.toml` puts this copy in its place with `[patch."https://gitlab.com/veloren/auth.git"]`.
Licence: GPL-3.0, as the original (`LICENSE`).

One change, in `src/lib.rs`, `AuthClient::register`: upstream sends the request and returns `Ok(())`
whatever the server answers. Here a refusal is `AuthClientError::ServerError(status, text)`, as in
the other calls, so the game can tell the player that a nickname is taken (409), reserved (403), and
so on (docs/design/ACCOUNTS.md). Nothing else differs: TLS, certificate roots and the HTTPS rule
are upstream's. `auth-common` still comes from the same git revision.

To update: copy `authc/` of the new upstream revision here, apply the change again, and bump the
revision in `client/Cargo.toml` and in `Cargo.toml` of this directory.
