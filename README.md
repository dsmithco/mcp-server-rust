# mcp-server-rust

A minimal Model Context Protocol (MCP) server written in Rust. Exposes two tools over stdio:

- `get_time(timezone?: string)` — current date and time in the given IANA timezone (defaults to UTC)
- `text_stats(text: string)` — character / word / line counts for an input string

Built on [rmcp](https://crates.io/crates/rmcp), the official Anthropic Rust SDK.

## Build and run

```bash
cargo build --release
./target/release/mcp-server-rust
```

The server speaks the MCP protocol over stdin/stdout. To use it with Claude Code, Claude Desktop, or any MCP client, point the client at the release binary:

```json
{
  "mcpServers": {
    "rust-tools": {
      "command": "/absolute/path/to/mcp-server-rust/target/release/mcp-server-rust"
    }
  }
}
```

## Companion repos

Same two tools, different languages:

- [mcp-server-ts](https://github.com/dsmithco/mcp-server-ts)
- [mcp-server-python](https://github.com/dsmithco/mcp-server-python)
- [mcp-server-go](https://github.com/dsmithco/mcp-server-go)

## License

MIT
