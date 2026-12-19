# ---- build
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY ui ui
RUN cargo build --release --locked

# ---- run: small image, no shell tools, non-root user
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /data argus \
    && mkdir -p /data && chown argus /data
COPY --from=build /src/target/release/argus /usr/local/bin/argus
USER argus
WORKDIR /data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["argus"]
CMD ["serve", "--addr", "0.0.0.0:8080", "--db", "/data/argus.db", "--secure-cookie"]
