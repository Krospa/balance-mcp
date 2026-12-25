//! Puts the icon, name and version into the Windows program.

include!("../../packaging/windows/resource.rs");

fn main() {
    add_windows_resources("balance-mcp command and MCP server");
}
