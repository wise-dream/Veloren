# Private Veloren auth server: implements the veloren-auth HTTP API used by the official client
# and server (generate_token / verify / username_to_uuid / uuid_to_username) with
# "any nickname + shared server password" semantics. Official python image (pinned) + argon2-cffi.
FROM python:3.12-slim@sha256:5b5fe805d367f8f5a359ded6ab2652b7f9a206453ee6ee789c0045ba6ec15016
RUN pip install --no-cache-dir argon2-cffi==23.1.0
COPY authd.py /app/authd.py
# Self-test at build time: Python prehash must equal the official Rust net_prehash (vectors made
# with fxhash 0.2.1 + rust-argon2 2.0.0, exactly as in gitlab.com/veloren/auth common/src/lib.rs).
RUN python3 -I /app/authd.py selftest
USER 14010:14010
EXPOSE 14010
ENTRYPOINT ["python3", "-I", "-u", "/app/authd.py"]
CMD ["serve"]
