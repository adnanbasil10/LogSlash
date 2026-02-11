# ---- Build Stage ----
FROM rust:1.82-slim AS builder

WORKDIR /app

# Install build dependencies.
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# Copy manifests first for layer caching.
COPY Cargo.toml Cargo.lock* ./

# Create a dummy main to cache dependency compilation.
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# Copy actual source and build.
COPY src/ src/
RUN touch src/main.rs && cargo build --release

# ---- Runtime Stage ----
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/logslash /usr/local/bin/logslash

# Create a non-root user.
RUN useradd -m -u 1000 -U -s /bin/sh -d /app logslash
USER logslash

EXPOSE 3100

ENTRYPOINT ["logslash"]
CMD ["--threshold", "100", "--window", "60", "--port", "3100"]
