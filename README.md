# RaveCMS - The Speed of Rust. The Familiarity of Ghost.

A high-performance, modern Rust-based implementation of the Ghost CMS protocol, designed for speed, extensibility, and modern web standards.

RaveCMS is a drop-in replacement for the standard Node.js Ghost server, re-engineered in Rust using the Axum web framework. It provides full compatibility with Ghost Handlebars themes while introducing a powerful WebAssembly (WASM) based plugin system for secure and performant customization.

## Key Features

- **10x Faster than Ghost, 100x Faster than WordPress**: Engineered for extreme performance and low-latency responses.
- **10x Less Memory**: Optimized resource usage with Rust's zero-cost abstractions and jemalloc management.
- **Sub-second Restarts**: Restart the server in less than a second.
- **Simplified Deployment**: No need for Node.js, PHP, or complex runtimes. A single, high-performance binary handles it all.
- **WASM Plugin Architecture**: Securely extend your CMS without modifying core code. Plugins execute in a sandboxed environment with explicit host permissions.
- **OpenSource MCP Server**: Integrated Model Context Protocol support for building AI-native agentic workflows.
- **Built-in Theme Editor**: A native tool for real-time theme customization and live development.
- **Native E-commerce Engine**: Support for physical products (Shopify-compatible), digital downloads, and event ticketing.
- **AI Content & Image Generation**: Native tools to generate high-quality text and visual assets directly within the CMS.
- **Affiliate Engine**: Built-in tracking and management for both recurring subscriptions and direct product sales.
- **Form & Quiz Designer**: Builder for creating interactive engagement and data collection points.

## Enhanced Security

RaveCMS is engineered to address the fundamental security vulnerabilities inherent in traditional PHP (WordPress) and Node.js (Ghost) environments:

- **Memory Safety by Design**: Built in Rust, RaveCMS eliminates entire classes of vulnerabilities like buffer overflows, use-after-free, and null pointer dereferences that are common in memory-unsafe languages.
- **WASM Sandboxing (Zero-Trust Plugins)**: Unlike WordPress or Node.js where plugins run with full access to the server's filesystem and environment, RaveCMS plugins execute in a highly isolated **Wasmtime sandbox**. They can only access host APIs (KV, DB, Network) that are explicitly granted to them, preventing malicious or poorly-written plugins from compromising the entire server.
- **Immutable Core**: The core server is a compiled binary. There is no source code to tampered with on the production server, and no "eval" or dynamic interpretation risks common in PHP/JS environments.
- **Secure Supply Chain**: By leveraging the Rust ecosystem and static compilation, RaveCMS significantly reduces the attack surface compared to the massive dependency trees found in Node.js/NPM or the unmanaged plugin ecosystems of WordPress.
- **Strict Architecture**: Clear separation between the host and guest (plugins) ensures that even a compromised plugin cannot escalate privileges to the underlying operating system.

## Frontend Philosophy: High Performance, No Bloat

Unlike traditional CMS admin panels that rely on massive, complex Single Page Applications (SPAs) built with React or Vue, RaveCMS takes a **lean, server-driven approach**:

- **Powered by HTMX**: We use **HTMX** to provide a fast, reactive, and SPA-like experience for the Admin Portal without the overhead of a heavy JavaScript framework.
- **Fast Initial Loads**: Because most logic stays on the server, the initial bundle size is minimal. The admin panel is ready instantly.
- **Reduced Client Complexity**: By avoiding the "bloat" of React, we reduce browser memory usage and eliminate the need for complex client-side state management.
- **Seamless Integration**: Using HTMX allows us to stay within the Rust/Handlebars ecosystem for both state and presentation, leading to a more maintainable and unified codebase.
- **Progressive Enhancement**: The admin site remains accessible and functional, focusing on the core web technologies (HTML/CSS) rather than executing megabytes of JavaScript.

## Architecture Overview

RaveCMS is structured for modularity and scalability:

- `src/api`: REST API controllers for both Frontend and Admin surfaces.
- `src/routes`: Axum router definitions and middleware (authentication, member context, etc.).
- `src/services`: Core logic for membership, billing, email, and content delivery.
- `src/plugins`: The WASM execution engine, including host API bindings for KV stores, DB access, and HTTP fetching.
- `src/models`: Database schema mappings and application state.
- `src/helpers`: Extensive Handlebars helper library for theme rendering.

## Getting Started

### Prerequisites

- Rust (latest stable)
- MySQL or MariaDB 8.0+
- [SQLx CLI](https://github.com/launchbadge/sqlx/tree/master/sqlx-cli) (for migrations and offline query prep)

### Quickstart

Get RaveCMS up and running in under five minutes with Docker Compose:

1. **Clone the repository and enter the project directory:**
   ```bash
   git clone https://github.com/Cartanza/ravecms-server.git
   cd ravecms-server
   ```

2. **Copy the example environment file:**
   ```bash
   cp .env.example .env
   ```

3. **Edit the `.env` file** — at a minimum, set a strong `DATABASE_PASSWORD` and update `GHOST_URL` if needed to match your site's address.

4. **Start the services:**
   ```bash
   docker compose up -d
   ```

5. **Visit the frontend** at [http://localhost:3000/](http://localhost:3000/)

6. **Set up your admin account** at [http://localhost:3000/ghost](http://localhost:3000/ghost) — you'll be prompted to create your first admin user on the initial visit.

### Configuration

Copy the example environment file and update your connection details:

```bash
cp .env.example .env
```

Key environment variables:
- `GHOST_URL`: The public-facing URL of your site.
- `APP_ENV`: Set to `production` for optimal performance (disables hot-reloading of templates).
- `GHOST_ADMIN_API_KEY`: Required for server-to-server operations and MCP integrations.
- `DATABASE_USER`: MySQL username
- `DATABASE_PASSWORD`: MySQL password
- `DATABASE_HOST`: MySQL host
- `DATABASE_PORT`: MySQL port
- `DATABASE_NAME`: MySQL database name
- `DATABASE_URL`: Connection string for your MySQL instance.

### Database Setup

Run migrations to prepare the database schema:

```bash
sqlx migrate run
```

### Running the Server

**Development Mode**:
```bash
cargo run
```

**Production Mode**:
```bash
APP_ENV=production cargo run --release
```
# Running with Local Host Database

To connect the container to your local Mac MySQL instance using docker, use `host.containers.internal`. This hostname is automatically configured by docker Machine on macOS to point to the host.

```bash
docker build -t ravecms:latest .
docker run \
  --env-file .env \
  -e DATABASE_HOST='host.containers.internal' \
  -p 3000:3000 \
  ravecms:latest

Or use docker-compose:

```bash
docker-compose up -d
```

### Offline Build Preparation (SQLx)

To build the application in an environment without database access (like the Docker build), you must first prepare the SQLx queries.

1. **Install SQLx CLI**:
   ```bash
   cargo install sqlx-cli --no-default-features --features native-tls,mysql
   ```

2. **Prepare Queries**:
   Ensure your database is running and the `DATABASE_URL` is set, then run:
   ```bash
   cargo sqlx prepare
   ```
   This generates the `.sqlx` directory which is used for offline verification during the Docker build.

### Running with docker Compose

If you have `docker-compose` or `podman-compose` installed, you can simply run:

```bash
docker-compose up
OR
podman-compose up
```

This will use the settings in `docker-compose.yml`, which is already configured to use `host.containers.internal` for the database.

The frontend is located here:
http://localhost:3000

The admin panel is located here:
http://localhost:3000/ghost

You'll be prompted to create an admin user on the first run. The default email/userid is ghost@example.com.

### Performance
Normally the app is running in Development Mode (APP_ENV=development), which is the default. In this mode, 
render_template re-registers and re-parses all 420++ template files on every single request to allow for live editing.

## Plugin System

RaveCMS features a unique WASM-based plugin architecture. Plugins can be written in Rust or TypeScript and run in a secure sandbox.

- Explore the [SDK](../ravecms-plugin-sdk) to start building.
- Check out the [Example Plugins](../ravecms-plugin-examples).

## License

This project is licensed under the [MIT License](LICENSE.md).

Copyright (c) 2026 Tony Tomasone

**Note**: Some components of this project are copyright Ghost.org and others and are subject to their own license restrictions.
