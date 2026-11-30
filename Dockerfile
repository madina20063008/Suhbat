# Suhbat server image (used by Render).

FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY . .
# The workspace release profile is tuned for a small WebAssembly file.
# The server wants speed instead, and a panic in one request must not
# take the whole server down, so override those two settings here.
ENV CARGO_PROFILE_RELEASE_OPT_LEVEL=3 \
    CARGO_PROFILE_RELEASE_PANIC=unwind
RUN cargo build --release --locked -p backend

FROM debian:bookworm-slim
# Run as an unprivileged user, not root.
RUN useradd --create-home --uid 10001 suhbat \
 && mkdir -p /data && chown suhbat /data
COPY --from=build /src/target/release/backend /usr/local/bin/suhbat
USER suhbat
ENV SUHBAT_DB=/data/suhbat.db
CMD ["suhbat"]
