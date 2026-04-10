# Builder runs on the HOST's native platform (no emulation)
ARG BUILDPLATFORM=linux/arm64
FROM --platform=${BUILDPLATFORM} docker.io/library/rust:bookworm AS builder

ARG TARGETARCH
ARG BUILDARCH=arm64

WORKDIR /app

# Install build deps; add cross-compilation tools only when cross-compiling to arm64
RUN apt-get update && apt-get install -y pkg-config && \
    if [ "$TARGETARCH" = "arm64" ] && [ "$BUILDARCH" != "arm64" ]; then \
      apt-get install -y gcc-aarch64-linux-gnu && \
      rustup target add aarch64-unknown-linux-gnu; \
    fi

# Reduce memory usage during compilation
# ENV CARGO_BUILD_JOBS=1
ENV RUSTFLAGS="-C codegen-units=1"
ENV SQLX_OFFLINE=true

# Copy manifests and SQLx metadata first (dependency caching layer)
COPY Cargo.toml Cargo.lock ./
COPY .sqlx .sqlx

# Pre-build dependencies with a dummy main (cache layer)
RUN mkdir -p src && echo 'fn main() {}' > src/main.rs && \
    mkdir -p migrations && \
    if [ "$TARGETARCH" = "arm64" ] && [ "$BUILDARCH" != "arm64" ]; then \
      export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
             CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
             PKG_CONFIG_ALLOW_CROSS=1; \
      cargo build --release --target aarch64-unknown-linux-gnu || true; \
    else \
      cargo build --release || true; \
    fi && \
    rm -rf src migrations

# Copy real source code and migrations
COPY src src
COPY migrations migrations
RUN touch src/main.rs

# Build for the target platform
RUN if [ "$TARGETARCH" = "arm64" ] && [ "$BUILDARCH" != "arm64" ]; then \
      export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
             CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
             PKG_CONFIG_ALLOW_CROSS=1; \
      cargo build --release --target aarch64-unknown-linux-gnu && \
      cp target/aarch64-unknown-linux-gnu/release/ravecms /tmp/ravecms; \
    else \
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

# Set production environment for optimized performance
ENV APP_ENV=production

# Run the application
CMD ["./ravecms"]
