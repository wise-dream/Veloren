# Private login server of Veldria (authd.py): the veloren-auth HTTP API used by the game client and
# server, with player accounts (AUTH_MODE=accounts) or one shared server password (AUTH_MODE=shared,
# the default). Official python image (pinned) + argon2-cffi.
FROM python:3.12-slim@sha256:5b5fe805d367f8f5a359ded6ab2652b7f9a206453ee6ee789c0045ba6ec15016
RUN pip install --no-cache-dir argon2-cffi==23.1.0
COPY authd.py test_authd.py /app/
# Checks at build time, so a broken program never becomes an image:
#  * the Python prehash equals the official Rust net_prehash (vectors made with fxhash 0.2.1 +
#    rust-argon2 2.0.0, exactly as in gitlab.com/veloren/auth common/src/lib.rs);
#  * registration, login, limits and the CLI, against a real server on a loopback port.
RUN python3 -I /app/authd.py selftest && python3 -I /app/test_authd.py
USER 14010:14010
EXPOSE 14010
ENTRYPOINT ["python3", "-I", "-u", "/app/authd.py"]
CMD ["serve"]
