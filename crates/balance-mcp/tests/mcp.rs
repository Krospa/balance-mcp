//! Drives the real binary with a real MCP client.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use rmcp::model::{CallToolRequestParams, ProtocolVersion};
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{ClientLifecycleMode, ClientServiceExt, RoleClient, ServiceExt};
use serde_json::{Value, json};
use tokio::process::Command;

type Client = RunningService<RoleClient, ()>;

fn command(root: &Path, write: bool) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_balance-mcp"));
    command.arg("serve").arg("--root").arg(root);
    if write {
        command.arg("--allow-write");
    }
    command
}

async fn connect(root: &Path, write: bool) -> Client {
    let transport = TokioChildProcess::new(command(root, write)).unwrap();
    ().serve(transport).await.unwrap()
}

/// Calls a tool; `Err` holds the message of a tool error.
async fn call(client: &Client, tool: &'static str, args: Value) -> Result<Value, String> {
    let args = args.as_object().unwrap().clone();
    let request = CallToolRequestParams::new(tool).with_arguments(args);
    let result = client.call_tool(request).await.unwrap();
    let text = result.content[0].as_text().unwrap().text.clone();
    if result.is_error == Some(true) {
        return Err(text);
    }
    let value = result.structured_content.unwrap();
    // Clients without structured output support read the same JSON as text.
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), value);
    Ok(value)
}

fn sandbox() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let models = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models");
    for name in ["survivor.json", "duel.json", "idle.json", "roguelite.json"] {
        fs::copy(Path::new(models).join(name), folder.path().join(name)).unwrap();
    }
    folder
}

async fn tool_names(client: &Client) -> Vec<String> {
    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    names
}

#[tokio::test]
async fn an_agent_can_fix_the_sample() {
    let folder = sandbox();
    let client = connect(folder.path(), true).await;
    let model = json!({ "model": "survivor.json" });

    let about = call(&client, "describe_model", model.clone())
        .await
        .unwrap();
    let path = "/items/crit_synergy/effects/0/value";
    let tunables = about["tunables"].as_array().unwrap();
    let crit = tunables.iter().find(|t| t["path"] == path).unwrap();
    assert_eq!(crit["bounds"], json!([1.05, 1.6]));

    let report = call(&client, "run_sim", model.clone()).await.unwrap();
    assert_eq!(report["verdict"], "FAIL");
    let run = report["metrics"]["peak_dps"]["highest_runs"][0].clone();
    let trace = call(
        &client,
        "inspect_run",
        json!({ "model": "survivor.json", "run": run }),
    )
    .await
    .unwrap();
    assert_eq!(trace["items"]["crit_synergy"], 2);

    let patch = json!([
        { "path": "/items/blast_radius/effects/0/value", "value": 0.85 },
        { "path": "/items/regeneration/effects/0/value", "value": 0.67 }
    ]);
    let before = fs::read_to_string(folder.path().join("survivor.json")).unwrap();
    let test = json!({ "model": "survivor.json", "changes": patch, "seed": 7 });
    let result = call(&client, "test_patch", test).await.unwrap();
    assert_eq!(result["verdict_after"], "PASS");
    let unchanged = fs::read_to_string(folder.path().join("survivor.json")).unwrap();
    assert_eq!(before, unchanged, "test_patch must not write");

    let apply = json!({
        "model": "survivor.json", "changes": patch, "model_hash": result["model_hash"]
    });
    let receipt = call(&client, "apply_patch", apply.clone()).await.unwrap();
    let report = call(&client, "run_sim", model).await.unwrap();
    assert_eq!(report["verdict"], "PASS");
    assert_eq!(report["model_hash"], receipt["model_hash"]);
    let backup = folder.path().join(receipt["backup"].as_str().unwrap());
    assert_eq!(fs::read_to_string(backup).unwrap(), before);

    // The hash is now out of date.
    let error = call(&client, "apply_patch", apply).await.unwrap_err();
    assert!(error.contains("has changed"), "{error}");
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn an_agent_can_ask_for_causes_and_fixes() {
    let folder = sandbox();
    let client = connect(folder.path(), false).await;
    let survivor = json!({ "model": "survivor.json", "runs": 300 });

    let table = call(&client, "compare_policies", survivor.clone());
    let table = table.await.unwrap();
    assert_eq!(table["policies"].as_object().unwrap().len(), 3);

    let impacts = call(&client, "item_impact", survivor.clone());
    let impacts = impacts.await.unwrap();
    assert_eq!(impacts["measure"], "share of 'win'");
    assert_eq!(impacts["items"].as_array().unwrap().len(), 6);

    let mut args = survivor;
    args["only"] = json!(["/items/crit_synergy"]);
    args["target"] = json!("dps_spread");
    let ranked = call(&client, "sensitivity", args.clone()).await.unwrap();
    assert_eq!(ranked["target"], "dps_spread");
    assert!(ranked["influences"][0]["change"].as_f64().unwrap() > 0.0);

    let met = json!({ "model": "duel.json", "max_changes": 1 });
    let result = call(&client, "suggest_patch", met).await.unwrap();
    assert_eq!(
        (&result["verdict"], &result["suggestions"]),
        (&json!("PASS"), &json!([]))
    );
    args["max_changes"] = json!(9);
    let error = call(&client, "suggest_patch", args).await.unwrap_err();
    assert!(error.contains("from 1 to 3"), "{error}");
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn an_agent_sees_what_a_profile_fixes() {
    let folder = sandbox();
    let client = connect(folder.path(), true).await;
    let model = json!({ "model": "roguelite.json", "runs": 200 });

    let about = json!({ "model": "roguelite.json" });
    let about = call(&client, "describe_model", about).await.unwrap();
    assert_eq!(about["overrides"]["parry_addict"]["parry_rate"], 0.95);
    let table = call(&client, "compare_policies", model.clone());
    let table = table.await.unwrap();
    let addict = &table["policies"]["parry_addict"];
    assert_eq!(addict["overrides"]["parry_rate"], 0.95);
    assert_eq!(addict["upgrades"]["armor"]["never_maxed"], 0.0);

    let mut args = model;
    args["policy"] = json!("parry_addict");
    let report = call(&client, "run_sim", args.clone()).await.unwrap();
    assert_eq!(report["overrides"]["parry_rate"], 0.95);
    let changes = json!([{ "path": "/params/parry_rate", "value": 0.5 }]);
    args["changes"] = changes.clone();
    let effect = call(&client, "test_patch", args).await.unwrap();
    assert_eq!(effect["metrics"]["runs"]["change"], 0.0);
    let players = json!(["parry_addict", "armor_first", "bruiser"]);
    assert_eq!(effect["fixed_by_profile"]["/params/parry_rate"], players);
    let apply = json!({
        "model": "roguelite.json", "changes": changes, "model_hash": effect["model_hash"]
    });
    let receipt = call(&client, "apply_patch", apply).await.unwrap();
    assert_eq!(receipt["fixed_by_profile"]["/params/parry_rate"], players);
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn writing_is_off_by_default() {
    let folder = sandbox();
    let client = connect(folder.path(), false).await;
    let read_only = [
        "compare_policies",
        "describe_model",
        "inspect_run",
        "item_impact",
        "model_format",
        "run_sim",
        "sensitivity",
        "suggest_patch",
        "test_patch",
        "validate_model",
    ];
    assert_eq!(tool_names(&client).await, read_only);
    let args = json!({ "model": "survivor.json", "model_hash": "x", "changes": [] });
    let request =
        CallToolRequestParams::new("apply_patch").with_arguments(args.as_object().unwrap().clone());
    assert!(client.call_tool(request).await.is_err());
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn mistakes_are_explained() {
    let folder = sandbox();
    fs::write(folder.path().join("bad.json"), r#"{ "schema_version": 1 }"#).unwrap();
    let client = connect(folder.path(), true).await;
    let result = call(&client, "validate_model", json!({ "model": "bad.json" }));
    let result = result.await.unwrap();
    assert_eq!(result["valid"], false);
    assert_eq!(result["warnings"], json!([]));
    assert!(
        result["issues"][0]["message"]
            .as_str()
            .unwrap()
            .contains("clock")
    );

    for (tool, args, message) in [
        (
            "run_sim",
            json!({ "model": "../x.json" }),
            "inside the served folder",
        ),
        ("run_sim", json!({ "model": "bad.json" }), "missing field"),
        (
            "run_sim",
            json!({ "model": "duel.json", "runs": 200_001 }),
            "from 1 to 200000",
        ),
        (
            "run_sim",
            json!({ "model": "duel.json", "policy": "x" }),
            "available: random",
        ),
        (
            "test_patch",
            json!({ "model": "duel.json", "changes": [{ "path": "/params/hp", "value": 1 }] }),
            "locked",
        ),
    ] {
        let error = call(&client, tool, args).await.unwrap_err();
        assert!(error.contains(message), "{tool}: {error}");
    }
    client.cancel().await.unwrap();
}

#[tokio::test]
async fn both_protocol_generations_work() {
    let folder = sandbox();
    for (mode, version) in [
        (
            ClientLifecycleMode::Initialize,
            ProtocolVersion::V_2025_11_25,
        ),
        (
            ClientLifecycleMode::Discover {
                preferred_versions: vec![ProtocolVersion::V_2026_07_28],
            },
            ProtocolVersion::V_2026_07_28,
        ),
    ] {
        let transport = TokioChildProcess::new(command(folder.path(), false)).unwrap();
        let client = ().serve_with_lifecycle(transport, mode).await.unwrap();
        let info = client.peer_info().unwrap();
        assert_eq!(info.protocol_version, version);
        assert!(info.instructions.as_ref().unwrap().contains("test_patch"));
        assert_eq!(tool_names(&client).await.len(), 10);
        let report = call(
            &client,
            "run_sim",
            json!({ "model": "duel.json", "runs": 100 }),
        );
        assert_eq!(report.await.unwrap()["runs"], 100);
        client.cancel().await.unwrap();
    }
}

#[test]
fn the_format_guide_example_is_valid_and_meets_its_targets() {
    // Git may check the file out with Windows line endings.
    let guide = include_str!("../src/model_format.md").replace("\r\n", "\n");
    let (_, rest) = guide.split_once("```json\n").unwrap();
    let (example, _) = rest.split_once("```").unwrap();
    let model = balance_mcp_core::Model::from_json(example).unwrap();
    let settings = balance_mcp_core::Settings::default();
    let limits = balance_mcp_core::Limits::default();
    let report = balance_mcp_core::Report::run(&model, &settings, &limits).unwrap();
    let verdict = report.verdict.unwrap();
    assert_eq!(
        verdict,
        balance_mcp_core::Verdict::Pass,
        "{:?}",
        report.targets
    );
}

#[tokio::test]
async fn a_closed_shop_is_a_warning() {
    let folder = sandbox();
    let model = json!({
        "schema_version": 1,
        "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "end" },
        "state": { "gold": 5 },
        "shop": { "blade": { "currency": "gold", "costs": [1] } },
        "rules": []
    });
    fs::write(folder.path().join("closed.json"), model.to_string()).unwrap();
    let client = connect(folder.path(), true).await;
    let result = call(&client, "validate_model", json!({ "model": "closed.json" }));
    let result = result.await.unwrap();
    assert_eq!(result["valid"], true);
    assert_eq!(result["issues"], json!([]));
    assert_eq!(result["warnings"][0]["pointer"], "/shop");
}

/// The one-click extension for the Claude desktop app starts the server the
/// way its manifest says, with the switch for writing off and on.
#[tokio::test]
async fn the_claude_extension_matches_the_server() {
    let manifest = include_str!("../../../packaging/mcpb/manifest.json");
    let manifest: Value = serde_json::from_str(manifest).unwrap();
    let mut listed: Vec<&str> = manifest["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    listed.sort_unstable();

    let folder = sandbox();
    for write in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_balance-mcp"));
        for arg in manifest["server"]["mcp_config"]["args"].as_array().unwrap() {
            let arg = arg.as_str().unwrap();
            command.arg(
                arg.replace("${user_config.models}", folder.path().to_str().unwrap())
                    .replace("${user_config.allow_write}", &write.to_string()),
            );
        }
        let client = ().serve(TokioChildProcess::new(command).unwrap()).await.unwrap();
        let mut names = tool_names(&client).await;
        assert_eq!(names.contains(&"apply_patch".to_owned()), write);
        names.retain(|n| n != "apply_patch");
        assert_eq!(names, listed);
    }
}
