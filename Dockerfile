# Builder runs on the HOST's native platform (no emulation)
ARG BUILDPLATFORM
FROM --platform=${BUILDPLATFORM} docker.io/library/rust:bookworm AS builder

ARG TARGETARCH

WORKDIR /app

# Detect native arch via uname -m (reliable, unlike BUILDARCH which podman may not set).
# Install cross-compilation tools based on host/target mismatch.
RUN NATIVE_ARCH=$(uname -m) && \
    apt-get update && apt-get install -y pkg-config && \
    if [ "$TARGETARCH" = "arm64" ] && [ "$NATIVE_ARCH" = "x86_64" ]; then \
      apt-get install -y gcc-aarch64-linux-gnu && \
      rustup target add aarch64-unknown-linux-gnu; \
    elif [ "$TARGETARCH" = "amd64" ] && [ "$NATIVE_ARCH" = "aarch64" ]; then \
      apt-get install -y gcc-x86-64-linux-gnu && \
      rustup target add x86_64-unknown-linux-gnu; \
    fi

# Reduce memory usage during compilation & enable release optimizations when built standalone
ENV CARGO_BUILD_JOBS=1
ENV RUSTFLAGS="-C codegen-units=1"
ENV CARGO_PROFILE_RELEASE_OPT_LEVEL=3
ENV CARGO_PROFILE_RELEASE_LTO=thin
ENV CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
ENV CARGO_PROFILE_RELEASE_STRIP=symbols
ENV SQLX_OFFLINE=true

# Copy manifests and SQLx metadata first (dependency caching layer)
COPY Cargo.toml Cargo.lock ./
COPY .sqlx .sqlx

# Pre-build dependencies with a dummy main (cache layer)
RUN NATIVE_ARCH=$(uname -m) && \
    mkdir -p src && echo 'fn main() {}' > src/main.rs && \
    mkdir -p migrations && \
    if [ "$TARGETARCH" = "arm64" ] && [ "$NATIVE_ARCH" = "x86_64" ]; then \
      export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
             CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
             PKG_CONFIG_ALLOW_CROSS=1; \
      cargo build --release --target aarch64-unknown-linux-gnu || true; \
    elif [ "$TARGETARCH" = "amd64" ] && [ "$NATIVE_ARCH" = "aarch64" ]; then \
      export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
             CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
             PKG_CONFIG_ALLOW_CROSS=1; \
      cargo build --release --target x86_64-unknown-linux-gnu || true; \
    else \
      cargo build --release || true; \
    fi && \
    rm -rf src migrations

# Copy real source code and migrations
COPY src src
COPY migrations migrations
RUN touch src/main.rs

# Build for the target platform
RUN NATIVE_ARCH=$(uname -m) && \
    echo "DEBUG: TARGETARCH=${TARGETARCH} NATIVE_ARCH=${NATIVE_ARCH}" && \
    if [ "$TARGETARCH" = "arm64" ] && [ "$NATIVE_ARCH" = "x86_64" ]; then \
      echo ">>> CROSS-COMPILING for arm64" && \
      export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
             CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
             PKG_CONFIG_ALLOW_CROSS=1; \
      cargo build --release --target aarch64-unknown-linux-gnu && \
      cp target/aarch64-unknown-linux-gnu/release/ravecms /tmp/ravecms; \
    elif [ "$TARGETARCH" = "amd64" ] && [ "$NATIVE_ARCH" = "aarch64" ]; then \
      echo ">>> CROSS-COMPILING for amd64" && \
      export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
             CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
             PKG_CONFIG_ALLOW_CROSS=1; \
      cargo build --release --target x86_64-unknown-linux-gnu && \
      cp target/x86_64-unknown-linux-gnu/release/ravecms /tmp/ravecms; \
    else \
      echo ">>> NATIVE BUILD" && \
      cargo build --release && \
      cp target/release/ravecms /tmp/ravecms; \
    fi

# Runtime image must specify TARGETPLATFORM to prevent podman cache sharing across architectures
ARG TARGETPLATFORM
FROM --platform=${TARGETPLATFORM} gcr.io/distroless/cc-debian12:nonroot

WORKDIR /app

# Copy the binary from the builder stage
COPY --from=builder --chown=nonroot:nonroot /tmp/ravecms .
# Copy default config and bootstrap data
COPY --from=builder --chown=nonroot:nonroot /app/src/shared/config/default.json ./config/default.json
COPY --from=builder --chown=nonroot:nonroot /app/src/shared/config/default-settings.json ./config/default-settings.json
COPY --from=builder --chown=nonroot:nonroot /app/src/shared/config/fixtures.json ./config/fixtures.json

# Expose the port
EXPOSE 3000

# Set production environment and low-RSS multi-container jemalloc/runtime tuning
ENV APP_ENV=production
ENV MALLOC_CONF="narenas:2,dirty_decay_ms:1000,muzzy_decay_ms:0,tcache_max:4096"
ENV TOKIO_WORKER_THREADS=2

# Run the application
CMD ["./ravecms"]
