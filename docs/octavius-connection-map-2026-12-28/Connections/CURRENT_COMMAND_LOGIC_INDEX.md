# Current registered command logic index

Source scan of the current Tauri handler list, Rust function definitions and literal UI references. Signatures and surrounding UI lines are copied from source. The UI excerpt may be a constant or wrapper. Follow its callers to establish reachability. Dynamically assembled names and indirect references may be absent. Registration alone does not establish runtime use.

301 registered names; 301 with a located Rust definition; 229 with a literal UI reference. See the [flow report](CURRENT_FRONTEND_BACKEND_CONNECTION_LOGIC.md) for ownership and lifecycle explanations.

## browser_cmd/control

### `octavius_browser_status`

Native definition

[control.rs:7–10](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L7-L10)

```rust
pub(crate) fn octavius_browser_status(
    _app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> browser::runtime::BrowserStatus {
```

Representative UI literal reference

[browser-agent-client.ts:553–558](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L553-L558)

```typescript
export const browserService = {
	status: async (): Promise<BrowserStatus> => {
		const pending = invokeNative<BrowserWireStatus>("octavius_browser_status");
		if (!pending) throw shellError();
		return status(await pending);
	},
```

Other UI files and first literal locations

[browser-agent-client.ts:555](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L555)

### `octavius_browser_open`

Native definition

[control.rs:27–30](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L27-L30)

```rust
pub(crate) async fn octavius_browser_open(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<browser::runtime::BrowserStatus, String> {
```

Representative UI literal reference

[browser-agent-client.ts:558–563](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L558-L563)

```typescript
	},
	open: async (): Promise<BrowserStatus> => {
		const pending = invokeNative<BrowserWireStatus>("octavius_browser_open");
		if (!pending) throw shellError();
		return status(await pending);
	},
```

Other UI files and first literal locations

[browser-agent-client.ts:560](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L560), [research-browser.ts:9](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L9)

### `octavius_browser_close`

Native definition

[control.rs:100–103](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L100-L103)

```rust
pub(crate) async fn octavius_browser_close(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
```

Representative UI literal reference

[browser-agent-client.ts:563–568](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L563-L568)

```typescript
	},
	close: () =>
		invokeNative<boolean>("octavius_browser_close") ?? Promise.resolve(false),
	clearSession: () =>
		invokeNative<boolean>("octavius_browser_clear_session") ??
		Promise.resolve(false),
```

Other UI files and first literal locations

[browser-agent-client.ts:565](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L565), [research-browser.ts:24](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L24)

### `octavius_browser_command`

Native definition

[control.rs:143–147](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L143-L147)

```rust
pub(crate) async fn octavius_browser_command(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	command: serde_json::Value,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[browser-agent-client.ts:453–458](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L453-L458)

```typescript
		download?: BrowserCommandResult["download"];
		tabs?: string[];
	}>("octavius_browser_command", {
		command: {
			...value,
			requestId,
```

Other UI files and first literal locations

[browser-agent-client.ts:455](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L455), [research-browser.ts:39](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L39)

### `octavius_browser_perceive`

Native definition

[control.rs:171–178](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L171-L178)

```rust
pub(crate) async fn octavius_browser_perceive(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    _session_id: String,
    tab_id: Option<String>,
    level: Option<u8>,
    intent: Option<String>,
) -> Result<browser::perception::model::PageModel, String> {
```

Representative UI literal reference

[browser-agent-client.ts:752–757](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L752-L757)

```typescript
		tabId?: string;
	}): Promise<PageModel> => {
		const pending = invokeNative<WirePageModel>("octavius_browser_perceive", {
			sessionId: "",
			tabId: options?.tabId ?? null,
			level: options?.level ?? 2,
```

Other UI files and first literal locations

[browser-agent-client.ts:754](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L754)

### `octavius_browser_act`

Native definition

[control.rs:211–215](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L211-L215)

```rust
pub(crate) async fn octavius_browser_act(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	command: serde_json::Value,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[browser-agent-client.ts:784–789](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L784-L789)

```typescript
			verified?: { verified: boolean; summary: string };
			settle?: { settled: boolean; waitedMs: number; reason: string };
		}>("octavius_browser_act", { command: { type: tag, ...payload } });
		if (!pending) throw shellError();
		const result = await pending;
		return {
```

Other UI files and first literal locations

[browser-agent-client.ts:786](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L786), [research-browser.ts:644](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L644)

### `octavius_browser_diagnostics`

Native definition

[control.rs:230](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L230)

```rust
pub(crate) fn octavius_browser_diagnostics(state: State<'_, AppState>) -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_browser_diag_snapshot`

Native definition

[control.rs:244–247](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L244-L247)

```rust
pub(crate) fn octavius_browser_diag_snapshot(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> serde_json::Value {
```

Representative UI literal reference

[browser-diagnostics.ts:51–56](../../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L51-L56)

```typescript
export async function fetchDiagSnapshot(): Promise<BrowserDiagSnapshot | null> {
	const pending = invokeNative<BrowserDiagSnapshot>(
		"octavius_browser_diag_snapshot",
	);
	if (!pending) return null;
	return pending;
```

Other UI files and first literal locations

[browser-diagnostics.ts:53](../../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L53)

### `octavius_browser_diag_events`

Native definition

[control.rs:289–293](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L289-L293)

```rust
pub(crate) fn octavius_browser_diag_events(
    subsystem: Option<String>,
    launch_id: Option<String>,
    limit: Option<usize>,
) -> serde_json::Value {
```

Representative UI literal reference

[browser-diagnostics.ts:65–70](../../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L65-L70)

```typescript
		events: BrowserDiagRecord[];
		tracePath: string;
	}>("octavius_browser_diag_events", {
		subsystem: filter?.subsystem ?? null,
		// Tauri v2 maps this onto the Rust `launch_id` parameter automatically;
		// sending snake_case here would be silently dropped.
```

Other UI files and first literal locations

[browser-diagnostics.ts:67](../../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L67)

### `octavius_browser_spawn_matrix`

Native definition

[control.rs:265](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L265)

```rust
pub(crate) fn octavius_browser_spawn_matrix() -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_browser_spawn_reproducer`

Native definition

[control.rs:278](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L278)

```rust
pub(crate) fn octavius_browser_spawn_reproducer() -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_browser_stop`

Native definition

[control.rs:313–316](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L313-L316)

```rust
pub(crate) async fn octavius_browser_stop(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
```

Representative UI literal reference

[browser-agent-client.ts:575–580](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L575-L580)

```typescript
	},
	stop: () =>
		invokeNative<boolean>("octavius_browser_stop") ?? Promise.resolve(false),
	/*
	 * Window verbs, and what they mean for an EMBEDDED browser.
	 *
```

Other UI files and first literal locations

[browser-agent-client.ts:577](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L577), [research-browser.ts:264](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L264)

### `octavius_browser_authorize`

Native definition

[control.rs:357–361](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L357-L361)

```rust
pub(crate) async fn octavius_browser_authorize(
    state: State<'_, AppState>,
    action_type: String,
    target_id: String,
) -> Result<String, String> {
```

Representative UI literal reference

[browser-agent-client.ts:982–987](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L982-L987)

```typescript
		command({ type: "download.request", url, filename, authorizationToken }),
	authorize: async (actionType: string, targetId: string): Promise<string> => {
		const pending = invokeNative<string>("octavius_browser_authorize", {
			actionType,
			targetId,
		});
```

Other UI files and first literal locations

[browser-agent-client.ts:984](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L984), [research-browser.ts:294](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L294)

### `octavius_browser_list_sessions`

Native definition

[control.rs:366–369](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L366-L369)

```rust
pub(crate) fn octavius_browser_list_sessions(
    _app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Vec<browser::runtime::BrowserStatus> {
```

Representative UI literal reference

[browser-agent-client.ts:569–574](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L569-L574)

```typescript
	sessions: async (): Promise<BrowserStatus[]> => {
		const pending = invokeNative<BrowserWireStatus[]>(
			"octavius_browser_list_sessions",
		);
		if (!pending) return [];
		return (await pending).map(status);
```

Other UI files and first literal locations

[browser-agent-client.ts:571](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L571)

### `octavius_browser_clear_session`

Native definition

[control.rs:379](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L379)

```rust
pub(crate) async fn octavius_browser_clear_session(state: State<'_, AppState>) -> Result<bool, String> {
```

Representative UI literal reference

[browser-agent-client.ts:565–570](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L565-L570)

```typescript
		invokeNative<boolean>("octavius_browser_close") ?? Promise.resolve(false),
	clearSession: () =>
		invokeNative<boolean>("octavius_browser_clear_session") ??
		Promise.resolve(false),
	sessions: async (): Promise<BrowserStatus[]> => {
		const pending = invokeNative<BrowserWireStatus[]>(
```

Other UI files and first literal locations

[browser-agent-client.ts:567](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L567)

### `octavius_browser_window_minimize`

Native definition

[control.rs:401](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L401)

```rust
pub(crate) async fn octavius_browser_window_minimize(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
```

Representative UI literal reference

[browser-agent-client.ts:596–601](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L596-L601)

```typescript
	 */
	minimize: () =>
		invokeNative<boolean>("octavius_browser_window_minimize") ??
		Promise.resolve(false),
	bringToFront: () =>
		invokeNative<boolean>("octavius_browser_window_front") ??
```

Other UI files and first literal locations

[browser-agent-client.ts:598](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L598)

### `octavius_browser_window_front`

Native definition

[control.rs:391](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L391)

```rust
pub(crate) async fn octavius_browser_window_front(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
```

Representative UI literal reference

[browser-agent-client.ts:599–604](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L599-L604)

```typescript
		Promise.resolve(false),
	bringToFront: () =>
		invokeNative<boolean>("octavius_browser_window_front") ??
		Promise.resolve(false),
	/*
	 * `navigate` is called from two places with different urgency: the agent
```

Other UI files and first literal locations

[browser-agent-client.ts:601](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L601)

## browser_cmd/host

### `octavius_browser_host_ensure`

Native definition

[host.rs:29–34](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L29-L34)

```rust
pub(crate) async fn octavius_browser_host_ensure(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    entry: Option<String>,
    request_id: Option<String>,
) -> Result<browser::host::HostSessionInfo, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1062–1067](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1062-L1067)

```typescript
	}): Promise<EmbeddedSession> => {
		const pending = invokeNative<EmbeddedSession>(
			"octavius_browser_host_ensure",
			{
				entry: opts?.entry ?? "manual-ui",
				requestId: opts?.requestId ?? null,
```

Other UI files and first literal locations

[browser-agent-client.ts:1064](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1064)

### `octavius_browser_host_set_bounds`

Native definition

[host.rs:60–67](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L60-L67)

```rust
pub(crate) async fn octavius_browser_host_set_bounds(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<browser::region::RegionPlan, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1078–1083](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1078-L1083)

```typescript
	): Promise<EmbeddedPlan> => {
		const pending = invokeNative<EmbeddedPlan>(
			"octavius_browser_host_set_bounds",
			{ x, y, width, height },
		);
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:1080](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1080)

### `octavius_browser_host_set_surface`

Native definition

[host.rs:78–86](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L78-L86)

```rust
pub(crate) async fn octavius_browser_host_set_surface(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
) -> Result<browser::host::SurfacePlacement, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1105–1110](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1105-L1110)

```typescript
	): Promise<EmbeddedSurfacePlacement> => {
		const pending = invokeNative<EmbeddedSurfacePlacement>(
			"octavius_browser_host_set_surface",
			{ x, y, width, height, visible },
		);
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:1107](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1107)

### `octavius_browser_host_geometry_proof`

Native definition

[host.rs:139–146](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L139-L146)

```rust
pub(crate) async fn octavius_browser_host_geometry_proof(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<browser::region::GeometryProof, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1136–1141](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1136-L1141)

```typescript
	): Promise<GeometryProof> => {
		const pending = invokeNative<GeometryProof>(
			"octavius_browser_host_geometry_proof",
			{ x, y, width, height },
		);
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:1138](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1138)

### `octavius_browser_host_set_visible`

Native definition

[host.rs:158–162](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L158-L162)

```rust
pub(crate) async fn octavius_browser_host_set_visible(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    visible: bool,
) -> Result<bool, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1112–1117](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1112-L1117)

```typescript
	},
	setEmbeddedVisible: async (visible: boolean): Promise<boolean> => {
		const pending = invokeNative<boolean>("octavius_browser_host_set_visible", {
			visible,
		});
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:1114](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1114)

### `octavius_browser_host_window_state`

Native definition

[host.rs:177–179](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L177-L179)

```rust
pub(crate) fn octavius_browser_host_window_state(
    state: State<'_, AppState>,
) -> browser::chromium_host::NativeWindowState {
```

Representative UI literal reference

[browser-agent-client.ts:1166–1171](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1166-L1171)

```typescript
			visible: boolean;
			minimized: boolean;
		}>("octavius_browser_host_window_state");
		if (!pending) return null;
		return pending;
	},
```

Other UI files and first literal locations

[browser-agent-client.ts:1168](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1168)

### `octavius_browser_host_session_info`

Native definition

[host.rs:184–187](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L184-L187)

```rust
pub(crate) fn octavius_browser_host_session_info(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> browser::host::HostSessionInfo {
```

Representative UI literal reference

[browser-agent-client.ts:1144–1149](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1144-L1149)

```typescript
	embeddedSession: async (): Promise<EmbeddedSession> => {
		const pending = invokeNative<EmbeddedSession>(
			"octavius_browser_host_session_info",
		);
		if (!pending) throw shellError();
		return pending;
```

Other UI files and first literal locations

[browser-agent-client.ts:1146](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1146)

### `octavius_browser_auth_prompt`

Native definition

[host.rs:109](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L109)

```rust
pub(crate) fn octavius_browser_auth_prompt(state: State<'_, AppState>) -> Option<String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_browser_set_popup_policy`

Native definition

[host.rs:116–119](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L116-L119)

```rust
pub(crate) fn octavius_browser_set_popup_policy(
    state: State<'_, AppState>,
    policy: String,
) -> Result<String, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_browser_host_destroy`

Native definition

[host.rs:192–195](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L192-L195)

```rust
pub(crate) async fn octavius_browser_host_destroy(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1194–1199](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1194-L1199)

```typescript
	 */
	destroyEmbedded: async (): Promise<boolean> => {
		const pending = invokeNative<boolean>("octavius_browser_host_destroy");
		if (!pending) throw shellError();
		return pending;
	},
```

Other UI files and first literal locations

[browser-agent-client.ts:1196](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1196)

### `octavius_browser_host_runtime_version`

Native definition

[host.rs:206](../../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L206)

```rust
pub(crate) fn octavius_browser_host_runtime_version() -> Result<String, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1179–1184](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1179-L1184)

```typescript
	runtimeVersion: async (): Promise<string> => {
		const pending = invokeNative<string>(
			"octavius_browser_host_runtime_version",
		);
		if (!pending) throw shellError();
		return pending;
```

Other UI files and first literal locations

[browser-agent-client.ts:1181](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1181), [research-browser.ts:356](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L356)

## browser_cmd/media

### `octavius_web_search`

Native definition

[media.rs:13–18](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L13-L18)

```rust
pub(crate) fn octavius_web_search(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	query: String,
	count: Option<u8>,
) -> Result<browser::search::WebSearchReport, String> {
```

Representative UI literal reference

[web-search-tools.ts:45–50](../../apps/editor-ui/src/features/editor/ai/tools/web-search-tools.ts#L45-L50)

```typescript
			),
			execute: async ({ query, count }) => {
				const pending = invokeNative<WebSearchReport>("octavius_web_search", {
					query,
					count: count ?? 6,
				});
```

Other UI files and first literal locations

[web-search-tools.ts:47](../../apps/editor-ui/src/features/editor/ai/tools/web-search-tools.ts#L47), [research-browser.ts:563](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L563)

### `octavius_media_search`

Native definition

[media.rs:47–52](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L47-L52)

```rust
pub(crate) async fn octavius_media_search(
    query: String,
    page_size: Option<u32>,
    page: Option<u32>,
    api_key: String,
) -> Result<media_search::MediaSearchResponse, String> {
```

Representative UI literal reference

[part_01.ts:74–79](../../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts#L74-L79)

```typescript
		total_results: number;
		provider: string;
	}>("octavius_media_search", {
		query: intent.normalizedQuery || intent.naturalLanguageQuery,
		// Tauri v2 takes command arguments in camelCase and maps them onto the
		// snake_case Rust params. Sending `page_size`/`api_key` made every call
```

Other UI files and first literal locations

[part_01.ts:76](../../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts#L76)

### `octavius_media_fetch`

Native definition

[media.rs:81–87](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L81-L87)

```rust
pub(crate) async fn octavius_media_fetch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    file_name: Option<String>,
    source_page_url: Option<String>,
) -> Result<ImportResult, String> {
```

Representative UI literal reference

[part_02.ts:232–237](../../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts#L232-L237)

```typescript
					id: string;
					name: string;
				}>("octavius_media_fetch", {
					url: r.downloadUrl,
					fileName: name,
					sourcePageUrl: r.sourceUrl ?? null,
```

Other UI files and first literal locations

[part_02.ts:234](../../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts#L234)

## browser_cmd/research_acquisition

### `octavius_browser_research_acquire`

Native definition

[research_acquisition.rs:50–58](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L50-L58)

```rust
pub(crate) async fn octavius_browser_research_acquire(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    source_url: String,
    direct_media_url: Option<String>,
    media_kind: String,
    requires_human: Option<bool>,
) -> Result<browser::research_acquisition::AcquisitionReport, String> {
```

Representative UI literal reference

[browser-agent-client.ts:726–731](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L726-L731)

```typescript
		requiresHuman?: boolean;
	}): Promise<unknown> => {
		const pending = invokeNative<unknown>("octavius_browser_research_acquire", {
			taskId: args.taskId,
			sourceUrl: args.sourceUrl,
			directMediaUrl: args.directMediaUrl ?? null,
```

Other UI files and first literal locations

[browser-agent-client.ts:728](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L728), [research-browser.ts:467](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L467)

### `octavius_browser_research_fulfill`

Native definition

[research_acquisition.rs:590–594](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L590-L594)

```rust
pub(crate) fn octavius_browser_research_fulfill(
    state: State<'_, AppState>,
    task_id: String,
    requested_assets: usize,
) -> Result<browser::research_fulfillment::FulfillmentVerdict, String> {
```

Representative UI literal reference

[browser-agent-client.ts:702–707](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L702-L707)

```typescript
		requestedAssets: number,
	): Promise<unknown> => {
		const pending = invokeNative<unknown>("octavius_browser_research_fulfill", {
			taskId,
			requestedAssets,
		});
```

Other UI files and first literal locations

[browser-agent-client.ts:704](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L704), [research-browser.ts:483](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L483)

### `octavius_browser_import_download`

Native definition

[research_acquisition.rs:718–723](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L718-L723)

```rust
pub(crate) async fn octavius_browser_import_download(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    download_id: String,
    expected_revision: Option<u64>,
) -> Result<ImportResult, String> {
```

Representative UI literal reference

[browser-agent-client.ts:990–995](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L990-L995)

```typescript
	},
	importDownload: (downloadId: string, expectedRevision?: number) => {
		const pending = invokeNative<unknown>("octavius_browser_import_download", {
			downloadId,
			expectedRevision,
		});
```

Other UI files and first literal locations

[browser-agent-client.ts:992](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L992), [research-browser.ts:324](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L324)

### `octavius_browser_add_to_timeline`

Native definition

[research_acquisition.rs:809–816](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L809-L816)

```rust
pub(crate) async fn octavius_browser_add_to_timeline(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    download_id: String,
    target_track_id: Option<String>,
    drop_time_ms: Option<f64>,
    expected_revision: Option<u64>,
) -> Result<DropMediaResult, String> {
```

Representative UI literal reference

[browser-agent-client.ts:1003–1008](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1003-L1008)

```typescript
		expectedRevision?: number,
	) => {
		const pending = invokeNative<unknown>("octavius_browser_add_to_timeline", {
			downloadId,
			targetTrackId,
			dropTimeMs,
```

Other UI files and first literal locations

[browser-agent-client.ts:1005](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1005), [research-browser.ts:340](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L340)

### `octavius_research_extract`

Native definition

[research_acquisition.rs:910–915](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L910-L915)

```rust
pub(crate) async fn octavius_research_extract(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    schema: serde_json::Value,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[research-tools.ts:52–57](../../apps/editor-ui/src/features/editor/ai/tools/research-tools.ts#L52-L57)

```typescript
					};
				}
				const pending = invokeNative<unknown>("octavius_research_extract", {
					url,
					schema:
						schema ??
```

Other UI files and first literal locations

[research-tools.ts:54](../../apps/editor-ui/src/features/editor/ai/tools/research-tools.ts#L54), [research-browser.ts:547](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L547)

## browser_cmd/research_session

### `octavius_browser_research_start`

Native definition

[research_session.rs:143–148](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L143-L148)

```rust
pub(crate) async fn octavius_browser_research_start(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	query: String,
	count: Option<u8>,
) -> Result<browser::research_start::ResearchStartReport, String> {
```

Representative UI literal reference

[browser-agent-client.ts:621–626](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L621-L626)

```typescript
	researchStart: async (query: string, count?: number): Promise<unknown> => {
		const pending = invokeNative<unknown>(
			"octavius_browser_research_start",
			count === undefined ? { query } : { query, count },
		);
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:623](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L623), [research-browser.ts:372](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L372)

### `octavius_browser_research_discover`

Native definition

[research_session.rs:215–219](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L215-L219)

```rust
pub(crate) async fn octavius_browser_research_discover(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	task_id: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[browser-agent-client.ts:646–651](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L646-L651)

```typescript
	researchDiscover: async (taskId: string): Promise<unknown> => {
		const pending = invokeNative<unknown>(
			"octavius_browser_research_discover",
			{ taskId },
		);
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:648](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L648), [research-browser.ts:404](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L404)

### `octavius_browser_research_expand`

Native definition

[research_session.rs:29–33](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L29-L33)

```rust
pub(crate) async fn octavius_browser_research_expand(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	task_id: String,
) -> Result<browser::research_expand::ExpandReport, String> {
```

Representative UI literal reference

[browser-agent-client.ts:632–637](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L632-L637)

```typescript
	 */
	researchExpand: async (taskId: string): Promise<unknown> => {
		const pending = invokeNative<unknown>("octavius_browser_research_expand", {
			taskId,
		});
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:634](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L634), [research-browser.ts:388](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L388)

### `octavius_browser_research_status`

Native definition

[research_session.rs:12–15](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L12-L15)

```rust
pub(crate) async fn octavius_browser_research_status(
	state: State<'_, AppState>,
	task_id: String,
) -> Result<browser::research_session::TaskReport, String> {
```

Representative UI literal reference

[browser-agent-client.ts:654–659](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L654-L659)

```typescript
	/** Re-read a task's measured progress (never the model's own count). */
	researchStatus: async (taskId: string): Promise<unknown> => {
		const pending = invokeNative<unknown>("octavius_browser_research_status", {
			taskId,
		});
		if (!pending) throw shellError();
```

Other UI files and first literal locations

[browser-agent-client.ts:656](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L656), [research-browser.ts:419](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L419)

### `octavius_browser_research_takeover`

Native definition

[research_session.rs:54–60](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L54-L60)

```rust
pub(crate) async fn octavius_browser_research_takeover(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	task_id: String,
	tab_id: Option<String>,
	reason: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[browser-agent-client.ts:667–672](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L667-L672)

```typescript
	): Promise<unknown> => {
		const pending = invokeNative<unknown>(
			"octavius_browser_research_takeover",
			{
				taskId,
				reason,
```

Other UI files and first literal locations

[browser-agent-client.ts:669](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L669), [research-browser.ts:435](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L435)

### `octavius_browser_research_resume`

Native definition

[research_session.rs:119–124](../../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L119-L124)

```rust
pub(crate) async fn octavius_browser_research_resume(
	app: tauri::AppHandle,
	state: State<'_, AppState>,
	task_id: String,
	tab_id: Option<String>,
) -> Result<browser::research_resume::ResumeReport, String> {
```

Representative UI literal reference

[browser-agent-client.ts:685–690](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L685-L690)

```typescript
	 */
	researchResume: async (taskId: string, tabId?: string): Promise<unknown> => {
		const pending = invokeNative<unknown>("octavius_browser_research_resume", {
			taskId,
			tabId: tabId ?? null,
		});
```

Other UI files and first literal locations

[browser-agent-client.ts:687](../../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L687), [research-browser.ts:451](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L451)

## commands/ai_cmd

### `octavius_ai_status`

Native definition

[ai_cmd.rs:10](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L10)

```rust
pub(crate) fn octavius_ai_status(state: State<'_, AppState>) -> AiStatus {
```

Native definition

[config.rs:6](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L6)

```rust
pub fn octavius_ai_status(gateway: &AiGatewayState) -> AiStatus {
```

Representative UI literal reference

[part_01.ts:293–298](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L293-L298)

```typescript
	transport: GatewayTransport = nativeTransport,
): Promise<GatewayStatus> | null {
	return transport.invoke<GatewayStatus>("octavius_ai_status");
}
/**
 * Submit a credential to the vault. Write-only: the key travels one way
```

Other UI files and first literal locations

[part_01.ts:295](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L295)

### `octavius_ai_configure`

Native definition

[ai_cmd.rs:15–21](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L15-L21)

```rust
pub(crate) fn octavius_ai_configure(
    state: State<'_, AppState>,
    provider_id: String,
    model: String,
    api_key: String,
    persist: bool,
) -> Result<AiStatus, String> {
```

Native definition

[config.rs:10–16](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L10-L16)

```rust
pub fn octavius_ai_configure(
    gateway: &AiGatewayState,
    provider_id: String,
    model: String,
    api_key: String,
    persist: bool,
) -> Result<AiStatus, String> {
```

Representative UI literal reference

[part_01.ts:307–312](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L307-L312)

```typescript
	transport: GatewayTransport = nativeTransport,
): Promise<GatewayStatus> | null {
	return transport.invoke<GatewayStatus>("octavius_ai_configure", {
		providerId,
		model,
		apiKey,
```

Other UI files and first literal locations

[part_01.ts:309](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L309)

### `octavius_ai_clear`

Native definition

[ai_cmd.rs:26](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L26)

```rust
pub(crate) fn octavius_ai_clear(state: State<'_, AppState>, wipe_vault: bool) -> Result<bool, String> {
```

Native definition

[config.rs:42](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L42)

```rust
pub fn octavius_ai_clear(gateway: &AiGatewayState, wipe_vault: bool) -> Result<bool, String> {
```

Representative UI literal reference

[part_01.ts:335–340](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L335-L340)

```typescript
	transport: GatewayTransport = nativeTransport,
): Promise<boolean> | null {
	return transport.invoke<boolean>("octavius_ai_clear", { wipeVault });
}
export function gatewayGenerate(
	body: Omit<GatewayChatBody, "stream"> & {
```

Other UI files and first literal locations

[part_01.ts:337](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L337)

### `octavius_ai_generate`

Native definition

[ai_cmd.rs:31–34](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L31-L34)

```rust
pub(crate) async fn octavius_ai_generate(
    state: State<'_, AppState>,
    request: LlmRequest,
) -> Result<LlmResponse, String> {
```

Native definition

[generate.rs:9–12](../../apps/desktop/src-tauri/src/ai/gateway/generate.rs#L9-L12)

```rust
pub async fn octavius_ai_generate(
    gateway: &AiGatewayState,
    request: LlmRequest,
) -> Result<LlmResponse, String> {
```

Representative UI literal reference

[part_01.ts:357–362](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L357-L362)

```typescript
		...rest
	} = body;
	return transport.invoke<GatewayLlmResponse>("octavius_ai_generate", {
		request: {
			provider_id: providerId,
			base_url: baseUrl ?? null,
```

Other UI files and first literal locations

[part_01.ts:359](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L359)

### `octavius_ai_stream`

Native definition

[ai_cmd.rs:39–43](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L39-L43)

```rust
pub(crate) async fn octavius_ai_stream(
    state: State<'_, AppState>,
    request: LlmRequest,
    on_event: Channel<GatewayEvent>,
) -> Result<String, String> {
```

Native definition

[stream.rs:14–18](../../apps/desktop/src-tauri/src/ai/gateway/stream.rs#L14-L18)

```rust
pub async fn octavius_ai_stream(
    gateway: &AiGatewayState,
    request: LlmRequest,
    on_event: Channel<GatewayEvent>,
) -> Result<String, String> {
```

Representative UI literal reference

[part_02.ts:145–150](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L145-L150)

```typescript
	const done = (async (): Promise<string> => {
		try {
			await transport.invoke<string>("octavius_ai_stream", {
				request: {
					provider_id: providerId,
					base_url: baseUrl ?? null,
```

Other UI files and first literal locations

[part_02.ts:147](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L147)

### `octavius_ai_cancel`

Native definition

[ai_cmd.rs:48](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L48)

```rust
pub(crate) fn octavius_ai_cancel(state: State<'_, AppState>, stream_id: String) -> Result<bool, String> {
```

Native definition

[config.rs:62](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L62)

```rust
pub fn octavius_ai_cancel(gateway: &AiGatewayState, stream_id: String) -> Result<bool, String> {
```

Representative UI literal reference

[part_02.ts:180–185](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L180-L185)

```typescript
			settle();
			void transport
				.invoke<boolean>("octavius_ai_cancel", { streamId })
				?.catch(() => console.warn("[ai] Native stream cancellation could not be confirmed"));
		},
	};
```

Other UI files and first literal locations

[part_02.ts:182](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L182)

### `octavius_ai_discover`

Native definition

[ai_cmd.rs:53–57](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L53-L57)

```rust
pub(crate) async fn octavius_ai_discover(
    state: State<'_, AppState>,
    provider_id: String,
    base_url: Option<String>,
) -> Result<Vec<String>, String> {
```

Native definition

[discover.rs:8–12](../../apps/desktop/src-tauri/src/ai/gateway/discover.rs#L8-L12)

```rust
pub async fn octavius_ai_discover(
    gateway: &AiGatewayState,
    provider_id: String,
    base_url: Option<String>,
) -> Result<Vec<String>, String> {
```

Representative UI literal reference

[part_02.ts:190–195](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L190-L195)

```typescript
	transport: GatewayTransport = nativeTransport,
): Promise<string[]> | null {
	return transport.invoke<string[]>("octavius_ai_discover", {
		providerId,
		baseUrl: baseUrl ?? null,
	});
```

Other UI files and first literal locations

[part_02.ts:192](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L192)

### `octavius_ai_test`

Native definition

[ai_cmd.rs:62–67](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L62-L67)

```rust
pub(crate) async fn octavius_ai_test(
    state: State<'_, AppState>,
    provider_id: String,
    base_url: Option<String>,
    model: String,
) -> Result<ConnectionTest, String> {
```

Native definition

[discover.rs:57–62](../../apps/desktop/src-tauri/src/ai/gateway/discover.rs#L57-L62)

```rust
pub async fn octavius_ai_test(
    gateway: &AiGatewayState,
    provider_id: String,
    base_url: Option<String>,
    model: String,
) -> Result<ConnectionTest, String> {
```

Representative UI literal reference

[part_02.ts:201–206](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L201-L206)

```typescript
	transport: GatewayTransport = nativeTransport,
): Promise<GatewayConnectionTest> | null {
	return transport.invoke<GatewayConnectionTest>("octavius_ai_test", {
		providerId,
		baseUrl: baseUrl ?? null,
		model,
```

Other UI files and first literal locations

[part_02.ts:203](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L203)

### `octavius_ai_stream_probe`

Native definition

[ai_cmd.rs:72–77](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L72-L77)

```rust
pub(crate) async fn octavius_ai_stream_probe(
    state: State<'_, AppState>,
    provider_id: String,
    base_url: Option<String>,
    model: String,
) -> Result<ai::gateway::ProbeReport, String> {
```

Native definition

[probe.rs:165–170](../../apps/desktop/src-tauri/src/ai/gateway/probe.rs#L165-L170)

```rust
pub async fn octavius_ai_stream_probe(
    gateway: &AiGatewayState,
    provider_id: String,
    base_url: Option<String>,
    model: String,
) -> Result<ProbeReport, String> {
```

Representative UI literal reference

[part_02.ts:220–225](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L220-L225)

```typescript
	transport: GatewayTransport = nativeTransport,
): Promise<GatewayAgentProbeReport> | null {
	return transport.invoke<GatewayAgentProbeReport>("octavius_ai_stream_probe", {
		providerId,
		baseUrl: baseUrl ?? null,
		model,
```

Other UI files and first literal locations

[part_02.ts:222](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L222)

### `octavius_ai_trace`

Native definition

[ai_cmd.rs:90](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L90)

```rust
pub(crate) fn octavius_ai_trace(event: String, detail: String) -> String {
```

Representative UI literal reference

[ai-trace.ts:66–71](../../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L66-L71)

```typescript
		console.log(`[ai] ${event}  ${detail}`);
	}
	const result = invoke("octavius_ai_trace", { event, detail });
	if (result && typeof (result as Promise<string>).catch === "function") {
		(result as Promise<string>).catch(() => undefined);
	}
```

Other UI files and first literal locations

[ai-trace.ts:68](../../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L68)

### `octavius_ai_trace_path`

Native definition

[ai_cmd.rs:98](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L98)

```rust
pub(crate) fn octavius_ai_trace_path() -> String {
```

Representative UI literal reference

[ai-trace.ts:95–100](../../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L95-L100)

```typescript
/** Ask the native side where the log file is (for surfacing in the UI). */
export function aiTracePath(): Promise<string | null> {
	const result = invoke("octavius_ai_trace_path") as Promise<string> | null;
	return result && typeof result.catch === "function"
		? result.catch(() => null)
		: Promise.resolve(null);
```

Other UI files and first literal locations

[ai-trace.ts:97](../../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L97)

### `octavius_ai_activate_provider`

Native definition

[ai_cmd.rs:103–107](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L103-L107)

```rust
pub(crate) fn octavius_ai_activate_provider(
    state: State<'_, AppState>,
    provider_id: String,
    model: String,
) -> Result<crate::ai::credentials::AiStatus, String> {
```

Native definition

[config.rs:29–33](../../apps/desktop/src-tauri/src/ai/gateway/config.rs#L29-L33)

```rust
pub fn octavius_ai_activate_provider(
    gateway: &AiGatewayState,
    provider_id: String,
    model: String,
) -> Result<AiStatus, String> {
```

Representative UI literal reference

[part_01.ts:325–330](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L325-L330)

```typescript
	transport: GatewayTransport = nativeTransport,
): Promise<GatewayStatus> | null {
	return transport.invoke<GatewayStatus>("octavius_ai_activate_provider", {
		providerId,
		model,
	});
```

Other UI files and first literal locations

[part_01.ts:327](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L327)

## commands/audio

### `octavius_audio_load`

Native definition

[audio.rs:82](../../apps/desktop/src-tauri/src/commands/audio.rs#L82)

```rust
pub(crate) async fn octavius_audio_load(state: State<'_, AppState>, assets_dir: String) -> Result<(), String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_play`

Native definition

[audio.rs:1867](../../apps/desktop/src-tauri/src/commands/audio.rs#L1867)

```rust
pub(crate) async fn octavius_audio_play(state: State<'_, AppState>) -> Result<(), String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_pause`

Native definition

[audio.rs:1887](../../apps/desktop/src-tauri/src/commands/audio.rs#L1887)

```rust
pub(crate) async fn octavius_audio_pause(state: State<'_, AppState>) -> Result<String, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_seek`

Native definition

[audio.rs:1904](../../apps/desktop/src-tauri/src/commands/audio.rs#L1904)

```rust
pub(crate) async fn octavius_audio_seek(state: State<'_, AppState>, time_ms: f64) -> Result<(), String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_set_volume`

Native definition

[audio.rs:1918–1921](../../apps/desktop/src-tauri/src/commands/audio.rs#L1918-L1921)

```rust
pub(crate) async fn octavius_audio_set_volume(
    state: State<'_, AppState>,
    volume_0_1: f32,
) -> Result<(), String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_set_fade`

Native definition

[audio.rs:1932–1936](../../apps/desktop/src-tauri/src/commands/audio.rs#L1932-L1936)

```rust
pub(crate) async fn octavius_audio_set_fade(
    _state: State<'_, AppState>,
    _fade_in_ms: f64,
    _fade_out_ms: f64,
) -> Result<(), String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_playhead`

Native definition

[audio.rs:1946](../../apps/desktop/src-tauri/src/commands/audio.rs#L1946)

```rust
pub(crate) async fn octavius_audio_playhead(state: State<'_, AppState>) -> Result<f64, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_is_active`

Native definition

[audio.rs:1957](../../apps/desktop/src-tauri/src/commands/audio.rs#L1957)

```rust
pub(crate) async fn octavius_audio_is_active(state: State<'_, AppState>) -> Result<bool, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_session_create`

Native definition

[audio.rs:311–315](../../apps/desktop/src-tauri/src/commands/audio.rs#L311-L315)

```rust
pub(crate) async fn octavius_audio_session_create(
    state: State<'_, AppState>,
    assets_dir: String,
    follow_transport: Option<bool>,
) -> Result<AudioSessionInfo, String> {
```

Representative UI literal reference

[native-audio-transport.ts:350–355](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L350-L355)

```typescript
		sessionCreate: (assetsDir: string, followTransport?: boolean) =>
			typed(
				invoke<NativeAudioSessionInfo>("octavius_audio_session_create", {
					assetsDir,
					followTransport,
				}),
```

Other UI files and first literal locations

[native-audio-transport.ts:352](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L352)

### `octavius_audio_session_play`

Native definition

[audio.rs:465–468](../../apps/desktop/src-tauri/src/commands/audio.rs#L465-L468)

```rust
pub(crate) async fn octavius_audio_session_play(
    state: State<'_, AppState>,
    follow_transport: Option<bool>,
) -> Result<String, String> {
```

Representative UI literal reference

[native-audio-transport.ts:357–362](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L357-L362)

```typescript

		sessionPlay: (followTransport?: boolean) =>
			settle(invoke<"armed" | "buffering">("octavius_audio_session_play", { followTransport })),

		sessionPause: () => settle(invoke<"paused" | "already-paused" | "no-session">("octavius_audio_session_pause")),

```

Other UI files and first literal locations

[native-audio-transport.ts:359](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L359)

### `octavius_audio_session_pause`

Native definition

[audio.rs:504](../../apps/desktop/src-tauri/src/commands/audio.rs#L504)

```rust
pub(crate) async fn octavius_audio_session_pause(state: State<'_, AppState>) -> Result<String, String> {
```

Representative UI literal reference

[native-audio-transport.ts:359–364](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L359-L364)

```typescript
			settle(invoke<"armed" | "buffering">("octavius_audio_session_play", { followTransport })),

		sessionPause: () => settle(invoke<"paused" | "already-paused" | "no-session">("octavius_audio_session_pause")),

		// `time_ms` on Rust; camelCase from JS.
		sessionSeek: (timeMs: number) =>
```

Other UI files and first literal locations

[native-audio-transport.ts:361](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L361)

### `octavius_audio_session_seek`

Native definition

[audio.rs:517–520](../../apps/desktop/src-tauri/src/commands/audio.rs#L517-L520)

```rust
pub(crate) async fn octavius_audio_session_seek(
    state: State<'_, AppState>,
    time_ms: f64,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:363–368](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L363-L368)

```typescript
		// `time_ms` on Rust; camelCase from JS.
		sessionSeek: (timeMs: number) =>
			settle(invoke<null>("octavius_audio_session_seek", { timeMs })),

		sessionPlayhead: () =>
			settle(invoke<number>("octavius_audio_session_playhead")),
```

Other UI files and first literal locations

[native-audio-transport.ts:365](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L365)

### `octavius_audio_session_playhead`

Native definition

[audio.rs:543–545](../../apps/desktop/src-tauri/src/commands/audio.rs#L543-L545)

```rust
pub(crate) async fn octavius_audio_session_playhead(
    state: State<'_, AppState>,
) -> Result<f64, String> {
```

Representative UI literal reference

[native-audio-transport.ts:366–371](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L366-L371)

```typescript

		sessionPlayhead: () =>
			settle(invoke<number>("octavius_audio_session_playhead")),

		sessionIsActive: () =>
			settle(invoke<boolean>("octavius_audio_session_is_active")),
```

Other UI files and first literal locations

[mds-client.ts:584](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L584), [native-audio-transport.ts:368](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L368)

### `octavius_audio_session_is_active`

Native definition

[audio.rs:556–558](../../apps/desktop/src-tauri/src/commands/audio.rs#L556-L558)

```rust
pub(crate) async fn octavius_audio_session_is_active(
    state: State<'_, AppState>,
) -> Result<bool, String> {
```

Representative UI literal reference

[native-audio-transport.ts:369–374](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L369-L374)

```typescript

		sessionIsActive: () =>
			settle(invoke<boolean>("octavius_audio_session_is_active")),

		sessionIsPlaying: () =>
			settle(invoke<boolean>("octavius_audio_session_is_playing")),
```

Other UI files and first literal locations

[mds-client.ts:585](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L585), [native-audio-transport.ts:371](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L371)

### `octavius_audio_session_is_playing`

Native definition

[audio.rs:569–571](../../apps/desktop/src-tauri/src/commands/audio.rs#L569-L571)

```rust
pub(crate) async fn octavius_audio_session_is_playing(
    state: State<'_, AppState>,
) -> Result<bool, String> {
```

Representative UI literal reference

[native-audio-transport.ts:372–377](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L372-L377)

```typescript

		sessionIsPlaying: () =>
			settle(invoke<boolean>("octavius_audio_session_is_playing")),

		// `clip_id`/`effect_id` on Rust; camelCase from JS.
		sessionSetEffectParam: (
```

Other UI files and first literal locations

[mds-client.ts:586](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L586), [native-audio-transport.ts:374](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L374)

### `octavius_audio_session_stats`

Native definition

[audio.rs:582–584](../../apps/desktop/src-tauri/src/commands/audio.rs#L582-L584)

```rust
pub(crate) async fn octavius_audio_session_stats(
    state: State<'_, AppState>,
) -> Result<Option<octavius_playback::audio_session::StreamStats>, String> {
```

Representative UI literal reference

[native-audio-transport.ts:515–520](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L515-L520)

```typescript

		sessionStats: () =>
			typed(invoke<NativeSessionStats>("octavius_audio_session_stats")),

		sessionPrepStats: () =>
			typed(invoke<NativeAudioPrepStats>("octavius_audio_session_prep_stats")),
```

Other UI files and first literal locations

[native-audio-transport.ts:517](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L517), [stage5-telemetry.ts:159](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L159), [audio-and-masks.ts:214](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts#L214)

### `octavius_audio_session_prep_stats`

Native definition

[audio.rs:593–595](../../apps/desktop/src-tauri/src/commands/audio.rs#L593-L595)

```rust
pub(crate) async fn octavius_audio_session_prep_stats(
    state: State<'_, AppState>,
) -> Result<Option<octavius_playback::audio_session::PrepReadiness>, String> {
```

Representative UI literal reference

[native-audio-transport.ts:518–523](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L518-L523)

```typescript

		sessionPrepStats: () =>
			typed(invoke<NativeAudioPrepStats>("octavius_audio_session_prep_stats")),

		effectCurve: (kind, params, xMin, xMax, points) =>
			typed(
```

Other UI files and first literal locations

[native-audio-transport.ts:520](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L520)

### `octavius_audio_session_is_rerendering`

Native definition

[audio.rs:602–605](../../apps/desktop/src-tauri/src/commands/audio.rs#L602-L605)

```rust
pub(crate) async fn octavius_audio_session_is_rerendering(
    state: State<'_, AppState>,
    clip_id: Option<String>,
) -> Result<bool, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_audio_session_set_effect_param`

Native definition

[audio.rs:624–630](../../apps/desktop/src-tauri/src/commands/audio.rs#L624-L630)

```rust
pub(crate) async fn octavius_audio_session_set_effect_param(
    state: State<'_, AppState>,
    clip_id: String,
    effect_id: String,
    param: String,
    value: serde_json::Value,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:382–387](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L382-L387)

```typescript
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_effect_param", {
					clipId,
					effectId,
					param,
```

Other UI files and first literal locations

[native-audio-transport.ts:384](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L384)

### `octavius_audio_session_set_clip_volume`

Native definition

[audio.rs:653–657](../../apps/desktop/src-tauri/src/commands/audio.rs#L653-L657)

```rust
pub(crate) async fn octavius_audio_session_set_clip_volume(
    state: State<'_, AppState>,
    clip_id: String,
    volume_pct: f64,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:392–397](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L392-L397)

```typescript
		sessionSetClipVolume: (clipId: string, volumePct: number) =>
			typed(
				invoke<null>("octavius_audio_session_set_clip_volume", {
					clipId,
					volumePct,
				}),
```

Other UI files and first literal locations

[native-audio-transport.ts:394](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L394)

### `octavius_audio_session_set_volume`

Native definition

[audio.rs:669–672](../../apps/desktop/src-tauri/src/commands/audio.rs#L669-L672)

```rust
pub(crate) async fn octavius_audio_session_set_volume(
    state: State<'_, AppState>,
    volume01: f64,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:400–405](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L400-L405)

```typescript
		// `volume_0_1: f32` on Rust; Tauri camelCase gives `volume01`.
		sessionSetVolume: (volume01: number) =>
			typed(invoke<null>("octavius_audio_session_set_volume", { volume01 })),

		// `clip_id`/`tracks` on Rust; camelCase from JS. Only the touched clip
		// is re-rendered natively.
```

Other UI files and first literal locations

[native-audio-transport.ts:402](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L402)

### `octavius_audio_session_set_clip_keyframes`

Native definition

[audio.rs:688–692](../../apps/desktop/src-tauri/src/commands/audio.rs#L688-L692)

```rust
pub(crate) async fn octavius_audio_session_set_clip_keyframes(
    state: State<'_, AppState>,
    clip_id: String,
    tracks: std::collections::HashMap<String, serde_json::Value>,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:409–414](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L409-L414)

```typescript
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_clip_keyframes", {
					clipId,
					tracks,
				}),
```

Other UI files and first literal locations

[native-audio-transport.ts:411](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L411)

### `octavius_audio_session_set_clip_range_effects`

Native definition

[audio.rs:745–749](../../apps/desktop/src-tauri/src/commands/audio.rs#L745-L749)

```rust
pub(crate) async fn octavius_audio_session_set_clip_range_effects(
    state: State<'_, AppState>,
    clip_id: String,
    range_effects: serde_json::Value,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:472–477](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L472-L477)

```typescript
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_clip_range_effects", {
					clipId,
					rangeEffects,
				}),
```

Other UI files and first literal locations

[native-audio-transport.ts:474](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L474)

### `octavius_audio_session_set_clip_pan`

Native definition

[audio.rs:704–708](../../apps/desktop/src-tauri/src/commands/audio.rs#L704-L708)

```rust
pub(crate) async fn octavius_audio_session_set_clip_pan(
    state: State<'_, AppState>,
    clip_id: String,
    pan: f64,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:417–422](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L417-L422)

```typescript
		// `pan` on Rust; camelCase from JS.
		sessionSetClipPan: (clipId: string, pan: number) =>
			typed(invoke<null>("octavius_audio_session_set_clip_pan", { clipId, pan })),

		sessionSetTrackEffectParam: (
			trackId: string,
```

Other UI files and first literal locations

[native-audio-transport.ts:419](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L419)

### `octavius_audio_session_set_track_effect_param`

Native definition

[audio.rs:722–728](../../apps/desktop/src-tauri/src/commands/audio.rs#L722-L728)

```rust
pub(crate) async fn octavius_audio_session_set_track_effect_param(
    state: State<'_, AppState>,
    track_id: String,
    effect_id: String,
    param: String,
    value: f64,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:426–431](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L426-L431)

```typescript
		) =>
			typed(
				invoke<null>("octavius_audio_session_set_track_effect_param", {
					trackId,
					effectId,
					param,
```

Other UI files and first literal locations

[native-audio-transport.ts:428](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L428)

### `octavius_audio_session_track_tap`

Native definition

[audio.rs:761–764](../../apps/desktop/src-tauri/src/commands/audio.rs#L761-L764)

```rust
pub(crate) async fn octavius_audio_session_track_tap(
    state: State<'_, AppState>,
    track_id: String,
) -> Result<Option<octavius_playback::audio_session::TrackTap>, String> {
```

Representative UI literal reference

[native-audio-transport.ts:450–455](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L450-L455)

```typescript
			const p = typed(
				invoke<NativeTrackTap | null>(
					"octavius_audio_session_track_tap",
					{ trackId },
				),
			)
```

Other UI files and first literal locations

[native-audio-transport.ts:452](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L452)

### `octavius_audio_session_tap`

Native definition

[audio.rs:778–783](../../apps/desktop/src-tauri/src/commands/audio.rs#L778-L783)

```rust
pub(crate) async fn octavius_audio_session_tap(
    state: State<'_, AppState>,
    frames: Option<usize>,
    columns: Option<usize>,
    fft_size: Option<usize>,
) -> Result<Option<octavius_playback::audio_session::SessionTap>, String> {
```

Representative UI literal reference

[native-audio-transport.ts:496–501](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L496-L501)

```typescript
			tapStats.maxOutstanding = Math.max(tapStats.maxOutstanding, tapStats.inFlight);
			const p = typed(
				invoke<NativeSessionTap>("octavius_audio_session_tap", {
					frames: options?.frames,
					columns: options?.columns,
					fftSize: options?.fftSize,
```

Other UI files and first literal locations

[native-audio-transport.ts:498](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L498)

### `octavius_audio_effect_curve`

Native definition

[audio.rs:800–806](../../apps/desktop/src-tauri/src/commands/audio.rs#L800-L806)

```rust
pub(crate) async fn octavius_audio_effect_curve(
    kind: String,
    params: std::collections::HashMap<String, serde_json::Value>,
    x_min: f64,
    x_max: f64,
    points: usize,
) -> Result<Vec<[f64; 2]>, String> {
```

Representative UI literal reference

[native-audio-transport.ts:522–527](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L522-L527)

```typescript
		effectCurve: (kind, params, xMin, xMax, points) =>
			typed(
				invoke<[number, number][]>("octavius_audio_effect_curve", {
					kind,
					params,
					xMin,
```

Other UI files and first literal locations

[native-audio-transport.ts:524](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L524)

### `octavius_audio_session_clip_preview`

Native definition

[audio.rs:814–819](../../apps/desktop/src-tauri/src/commands/audio.rs#L814-L819)

```rust
pub(crate) async fn octavius_audio_session_clip_preview(
    state: State<'_, AppState>,
    clip_id: String,
    effect: Option<serde_json::Value>,
    columns: Option<usize>,
) -> Result<octavius_playback::audio_session::ClipPreview, String> {
```

Representative UI literal reference

[native-audio-transport.ts:538–543](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L538-L543)

```typescript
		) =>
			typed(
				invoke<NativeClipPreview>("octavius_audio_session_clip_preview", {
					clipId,
					effect: effect ?? null,
					columns,
```

Other UI files and first literal locations

[native-audio-transport.ts:540](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L540)

### `octavius_audio_session_dispose`

Native definition

[audio.rs:838–840](../../apps/desktop/src-tauri/src/commands/audio.rs#L838-L840)

```rust
pub(crate) async fn octavius_audio_session_dispose(
    state: State<'_, AppState>,
) -> Result<(), String> {
```

Representative UI literal reference

[native-audio-transport.ts:546–551](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L546-L551)

```typescript

		sessionDispose: () =>
			settle(invoke<null>("octavius_audio_session_dispose")),

		getTapPollStats: () => ({ ...tapStats }),
	};
```

Other UI files and first literal locations

[native-audio-transport.ts:548](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L548)

### `octavius_audio_diagnose`

Native definition

[audio.rs:877](../../apps/desktop/src-tauri/src/commands/audio.rs#L877)

```rust
pub(crate) fn octavius_audio_diagnose(state: State<'_, AppState>) -> Vec<AudioSourceReport> {
```

Representative UI literal reference

[native-readback-client.ts:176–181](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L176-L181)

```typescript
			settle(invoke<NativePreviewDiagnostics>("octavius_preview_diagnostics")),
		readAudioDiagnostics: () =>
			settle(invoke<AudioSourceReport[]>("octavius_audio_diagnose")),
		setDecodeDiagnosis: (enabled: boolean) =>
			settle(invoke<void>("octavius_preview_decode_diagnosis", { enabled })).then(
				() => undefined,
```

Other UI files and first literal locations

[native-readback-client.ts:178](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L178)

### `octavius_audio_waveform_bytes`

Native definition

[audio.rs:1353–1356](../../apps/desktop/src-tauri/src/commands/audio.rs#L1353-L1356)

```rust
pub(crate) fn octavius_audio_waveform_bytes(
    state: State<'_, AppState>,
    native_path: String,
) -> Result<WaveformBytesView, String> {
```

Representative UI literal reference

[native-waveform-client.ts:127–132](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L127-L132)

```typescript
		readAudioBytes: (nativePath: string) =>
			settle(
				invoke<NativeWaveformBytes>("octavius_audio_waveform_bytes", {
					nativePath,
				}),
			),
```

Other UI files and first literal locations

[native-waveform-client.ts:129](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L129)

### `octavius_audio_waveform_peaks`

Native definition

[audio.rs:1435–1443](../../apps/desktop/src-tauri/src/commands/audio.rs#L1435-L1443)

```rust
pub(crate) async fn octavius_audio_waveform_peaks(
    state: State<'_, AppState>,
    native_path: String,
    start_sec: f64,
    duration_sec: f64,
    buckets: usize,
    asset_id: Option<String>,
    audio_stream: Option<usize>,
) -> Result<WaveformPeaksView, String> {
```

Representative UI literal reference

[native-waveform-client.ts:135–140](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L135-L140)

```typescript
		readWaveformPeaks: (request) =>
			settle(
				invoke<NativeWaveformPeaks>("octavius_audio_waveform_peaks", {
					nativePath: request.nativePath,
					startSec: request.startSec,
					durationSec: request.durationSec,
```

Other UI files and first literal locations

[native-waveform-client.ts:137](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L137)

### `octavius_audio_waveform_prepare`

Native definition

[audio.rs:1641–1647](../../apps/desktop/src-tauri/src/commands/audio.rs#L1641-L1647)

```rust
pub(crate) async fn octavius_audio_waveform_prepare(
    state: State<'_, AppState>,
    native_path: String,
    duration_secs: f64,
    asset_id: Option<String>,
    audio_stream: Option<usize>,
) -> Result<WaveformPrepareView, String> {
```

Representative UI literal reference

[native-waveform-client.ts:146–151](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L146-L151)

```typescript
		prepareWaveform: (request) =>
			settle(
				invoke<unknown>("octavius_audio_waveform_prepare", {
					nativePath: request.nativePath,
					durationSec: request.durationSec,
					assetId: request.assetId ?? null,
```

Other UI files and first literal locations

[native-waveform-client.ts:148](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L148)

### `octavius_audio_analyze`

Native definition

[audio.rs:1833–1837](../../apps/desktop/src-tauri/src/commands/audio.rs#L1833-L1837)

```rust
pub(crate) async fn octavius_audio_analyze(
    state: State<'_, AppState>,
    native_path: String,
    options: Option<ner_audio::analysis::AnalysisOptions>,
) -> Result<ner_audio::analysis::AnalysisReport, String> {
```

Representative UI literal reference

[native-audio-analysis-client.ts:179–184](../../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L179-L184)

```typescript
	return {
		analyze: (nativePath: string, options?: AnalysisOptions | null) => {
			const pending = invoke<AudioAnalysisReport>("octavius_audio_analyze", {
				nativePath,
				...(options ? { options } : {}),
			});
```

Other UI files and first literal locations

[native-audio-analysis-client.ts:181](../../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L181), [audio-and-masks.ts:198](../../apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts#L198)

## commands/audio_lab

### `octavius_audio_lab_process`

Native definition

[audio_lab.rs:211–217](../../apps/desktop/src-tauri/src/commands/audio_lab.rs#L211-L217)

```rust
pub(crate) async fn octavius_audio_lab_process(
    app: tauri::AppHandle,
    native_path: String,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
    fx_state: serde_json::Value,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-audio-lab-client.ts:100–105](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L100-L105)

```typescript
		process: (args) => {
			const pending = invoke<AudioLabProcessReport>(
				"octavius_audio_lab_process",
				{
					nativePath: args.nativePath,
					...(args.inMs != null ? { inMs: args.inMs } : {}),
```

Other UI files and first literal locations

[native-audio-lab-client.ts:102](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L102)

### `octavius_audio_lab_apply`

Native definition

[audio_lab.rs:279–287](../../apps/desktop/src-tauri/src/commands/audio_lab.rs#L279-L287)

```rust
pub(crate) async fn octavius_audio_lab_apply(
    app: tauri::AppHandle,
    native_path: String,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
    fx_state: serde_json::Value,
    display_name: Option<String>,
    expected_epoch: Option<String>,
) -> Result<PreparedAudioLabResult, String> {
```

Representative UI literal reference

[native-audio-lab-client.ts:111–116](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L111-L116)

```typescript
		},
		apply: (args) => {
			const pending = invoke<NativeImportResult & { asset?: MediaAsset | null }>("octavius_audio_lab_apply", {
				nativePath: args.nativePath,
				...(args.inMs != null ? { inMs: args.inMs } : {}),
				...(args.outMs != null ? { outMs: args.outMs } : {}),
```

Other UI files and first literal locations

[native-audio-lab-client.ts:113](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L113)

## commands/audio_output

### `octavius_audio_output_devices`

Native definition

[audio_output.rs:64](../../apps/desktop/src-tauri/src/commands/audio_output.rs#L64)

```rust
pub(crate) async fn octavius_audio_output_devices() -> Result<Vec<AudioOutputDeviceView>, String> {
```

Representative UI literal reference

[native-audio-output.ts:8–13](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L8-L13)

```typescript

export async function listAudioOutputDevices(): Promise<AudioOutputDeviceView[]> {
	const pending = invokeNative<AudioOutputDeviceView[]>("octavius_audio_output_devices");
	if (!pending) return [];
	try {
		return await pending;
```

Other UI files and first literal locations

[native-audio-output.ts:10](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L10)

### `octavius_audio_output_set`

Native definition

[audio_output.rs:81–85](../../apps/desktop/src-tauri/src/commands/audio_output.rs#L81-L85)

```rust
pub(crate) async fn octavius_audio_output_set(
    app: AppHandle,
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<Vec<AudioOutputDeviceView>, String> {
```

Representative UI literal reference

[native-audio-output.ts:21–26](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L21-L26)

```typescript
	name: string | null,
): Promise<AudioOutputDeviceView[]> {
	const pending = invokeNative<AudioOutputDeviceView[]>("octavius_audio_output_set", { name });
	if (!pending) throw new Error("Audio output selection requires the native shell");
	return pending;
}
```

Other UI files and first literal locations

[native-audio-output.ts:23](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L23)

## commands/cache

### `octavius_cache_stats`

Native definition

[cache.rs:34](../../apps/desktop/src-tauri/src/commands/cache.rs#L34)

```rust
pub(crate) fn octavius_cache_stats(state: State<'_, AppState>) -> CacheStats {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_cache_clear`

Native definition

[cache.rs:40](../../apps/desktop/src-tauri/src/commands/cache.rs#L40)

```rust
pub(crate) fn octavius_cache_clear(state: State<'_, AppState>) {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_cache_set_capacity`

Native definition

[cache.rs:46](../../apps/desktop/src-tauri/src/commands/cache.rs#L46)

```rust
pub(crate) fn octavius_cache_set_capacity(state: State<'_, AppState>, capacity: usize) -> CacheStats {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_cache_invalidate`

Native definition

[cache.rs:54](../../apps/desktop/src-tauri/src/commands/cache.rs#L54)

```rust
pub(crate) fn octavius_cache_invalidate(state: State<'_, AppState>, from_ms: f64) {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_cache_tier`

Native definition

[cache.rs:61](../../apps/desktop/src-tauri/src/commands/cache.rs#L61)

```rust
pub(crate) fn octavius_cache_tier(state: State<'_, AppState>, time_ms: f64) -> String {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/captions

### `octavius_captions_probe`

Native definition

[captions.rs:99](../../apps/desktop/src-tauri/src/commands/captions.rs#L99)

```rust
pub(crate) fn octavius_captions_probe(app: AppHandle) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-captions-client.ts:103–108](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L103-L108)

```typescript
/** Read host capability facts and the two explicit model tiers. */
export function probeCaptions(): Promise<CaptionProbe | null> {
	return invokeNative<CaptionProbe>("octavius_captions_probe") ?? Promise.resolve(null);
}

export function captionModels(profile: CaptionProfileId): Promise<CaptionModelInfo[] | null> {
```

Other UI files and first literal locations

[native-captions-client.ts:105](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L105)

### `octavius_captions_status`

Native definition

[captions.rs:139](../../apps/desktop/src-tauri/src/commands/captions.rs#L139)

```rust
pub(crate) fn octavius_captions_status(app: AppHandle, profile: String) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-captions-client.ts:107–112](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L107-L112)

```typescript

export function captionModels(profile: CaptionProfileId): Promise<CaptionModelInfo[] | null> {
	return invokeNative<CaptionModelInfo[]>("octavius_captions_status", { profile })
		?? Promise.resolve(null);
}

```

Other UI files and first literal locations

[native-captions-client.ts:109](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L109)

### `octavius_captions_download`

Native definition

[captions.rs:147–152](../../apps/desktop/src-tauri/src/commands/captions.rs#L147-L152)

```rust
pub(crate) async fn octavius_captions_download(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: String,
    job_id: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-captions-client.ts:115–120](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L115-L120)

```typescript
	const jobId = newJobId("caption-download");
	lastDownloadJobId = jobId;
	return invokeNative<CaptionModelInfo[]>("octavius_captions_download", { profile, jobId })
		?? Promise.resolve(null);
}

```

Other UI files and first literal locations

[native-captions-client.ts:117](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L117)

### `octavius_captions_cancel_download`

Native definition

[captions.rs:187–190](../../apps/desktop/src-tauri/src/commands/captions.rs#L187-L190)

```rust
pub(crate) fn octavius_captions_cancel_download(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
```

Representative UI literal reference

[native-captions-client.ts:122–127](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L122-L127)

```typescript
	const id = jobId ?? lastDownloadJobId;
	if (!id) return Promise.resolve(null);
	return invokeNative<void>("octavius_captions_cancel_download", { jobId: id })
		?? Promise.resolve(null);
}

```

Other UI files and first literal locations

[native-captions-client.ts:124](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L124)

### `octavius_captions_import`

Native definition

[captions.rs:202–204](../../apps/desktop/src-tauri/src/commands/captions.rs#L202-L204)

```rust
pub(crate) async fn octavius_captions_import(
    app: AppHandle, profile: String, role: String, path: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-captions-client.ts:131–136](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L131-L136)

```typescript
	path: string,
): Promise<CaptionModelInfo[] | null> {
	return invokeNative<CaptionModelInfo[]>("octavius_captions_import", { profile, role, path })
		?? Promise.resolve(null);
}

```

Other UI files and first literal locations

[native-captions-client.ts:133](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L133)

### `octavius_captions_generate`

Native definition

[captions.rs:219–228](../../apps/desktop/src-tauri/src/commands/captions.rs#L219-L228)

```rust
pub(crate) async fn octavius_captions_generate(
    app: AppHandle,
    state: State<'_, AppState>,
    source_path: String,
    language: String,
    intensity: String,
    profile: String,
    words_per_line: usize,
    job_id: String,
) -> Result<GenerateResult, String> {
```

Representative UI literal reference

[native-captions-client.ts:145–150](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L145-L150)

```typescript
	const jobId = args.jobId ?? newJobId("caption-generate");
	lastGenerateJobId = jobId;
	return invokeNative<NativeCaptionResult>("octavius_captions_generate", {
		sourcePath: args.sourcePath,
		language: args.language,
		intensity: args.intensity,
```

Other UI files and first literal locations

[native-captions-client.ts:147](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L147)

### `octavius_captions_cancel_generate`

Native definition

[captions.rs:326–329](../../apps/desktop/src-tauri/src/commands/captions.rs#L326-L329)

```rust
pub(crate) fn octavius_captions_cancel_generate(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
```

Representative UI literal reference

[native-captions-client.ts:158–163](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L158-L163)

```typescript
	const id = jobId ?? lastGenerateJobId;
	if (!id) return Promise.resolve(null);
	return invokeNative<void>("octavius_captions_cancel_generate", { jobId: id })
		?? Promise.resolve(null);
}

```

Other UI files and first literal locations

[native-captions-client.ts:160](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L160)

## commands/clipping

### `octavius_clipping_start`

Native definition

[clipping.rs:111–116](../../apps/desktop/src-tauri/src/commands/clipping.rs#L111-L116)

```rust
pub(crate) fn octavius_clipping_start(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    language: Option<String>,
) -> Result<ClippingStartResult, String> {
```

Representative UI literal reference

[native-clipping-client.ts:145–150](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L145-L150)

```typescript
): Promise<ClippingStartDto> {
  return settle(
    invokeNative<ClippingStartDto>("octavius_clipping_start", {
      clipId,
      language: language ?? null,
    }),
```

Other UI files and first literal locations

[native-clipping-client.ts:147](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L147)

### `octavius_clipping_cancel`

Native definition

[clipping.rs:250](../../apps/desktop/src-tauri/src/commands/clipping.rs#L250)

```rust
pub(crate) fn octavius_clipping_cancel(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
```

Representative UI literal reference

[native-clipping-client.ts:154–159](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L154-L159)

```typescript

export function cancelClipping(jobId: string): Promise<void> {
  return settle(invokeNative<void>("octavius_clipping_cancel", { jobId }), "octavius_clipping_cancel");
}

export function clippingStatus(jobId: string): Promise<ClippingStatusDto> {
```

Other UI files and first literal locations

[native-clipping-client.ts:156](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L156)

### `octavius_clipping_status`

Native definition

[clipping.rs:261](../../apps/desktop/src-tauri/src/commands/clipping.rs#L261)

```rust
pub(crate) fn octavius_clipping_status(state: State<'_, AppState>, job_id: String) -> Result<ClippingStatusDto, String> {
```

Representative UI literal reference

[native-clipping-client.ts:159–164](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L159-L164)

```typescript
export function clippingStatus(jobId: string): Promise<ClippingStatusDto> {
  return settle(
    invokeNative<ClippingStatusDto>("octavius_clipping_status", { jobId }),
    "octavius_clipping_status",
  );
}
```

Other UI files and first literal locations

[native-clipping-client.ts:161](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L161)

### `octavius_clipping_results`

Native definition

[clipping.rs:274](../../apps/desktop/src-tauri/src/commands/clipping.rs#L274)

```rust
pub(crate) fn octavius_clipping_results(app: AppHandle, clip_id: String) -> Result<Option<crate::commands::clipping_dto::ClipSetDto>, String> {
```

Representative UI literal reference

[native-clipping-client.ts:166–171](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L166-L171)

```typescript
export function clippingResults(clipId: string): Promise<ClipSetDto | null> {
  return settle(
    invokeNative<ClipSetDto | null>("octavius_clipping_results", { clipId }),
    "octavius_clipping_results",
  );
}
```

Other UI files and first literal locations

[native-clipping-client.ts:168](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L168)

### `octavius_clipping_delete`

Native definition

[clipping.rs:338–342](../../apps/desktop/src-tauri/src/commands/clipping.rs#L338-L342)

```rust
pub(crate) fn octavius_clipping_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
) -> Result<(), String> {
```

Representative UI literal reference

[native-clipping-client.ts:172–177](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L172-L177)

```typescript

export function deleteClipping(clipId: string): Promise<void> {
  return settle(invokeNative<void>("octavius_clipping_delete", { clipId }), "octavius_clipping_delete");
}

export function importClipping(
```

Other UI files and first literal locations

[native-clipping-client.ts:174](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L174)

## commands/clipping_import

### `octavius_clipping_import`

Native definition

[clipping_import.rs:20–26](../../apps/desktop/src-tauri/src/commands/clipping_import.rs#L20-L26)

```rust
pub(crate) async fn octavius_clipping_import(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    candidate_ids: Vec<String>,
    expected_revision: Option<u64>,
) -> Result<ClippingImportResult, String> {
```

Representative UI literal reference

[native-clipping-client.ts:181–186](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L181-L186)

```typescript
): Promise<ClippingImportDto> {
  return settle(
    invokeNative<ClippingImportDto>("octavius_clipping_import", {
      clipId,
      candidateIds,
      expectedRevision: expectedRevision ?? null,
```

Other UI files and first literal locations

[native-clipping-client.ts:183](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L183)

## commands/dispatch

### `octavius_dispatch`

Native definition

[dispatch.rs:164–172](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L164-L172)

```rust
pub(crate) fn octavius_dispatch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    command: serde_json::Value,
    // Optional MDS trace correlation supplied by the frontend MDS client.
    // Missing values (legacy callers / UI) are valid: a new trace is allocated.
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<bool, String> {
```

Representative UI literal reference

[native-content-driver.ts:479–484](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L479-L484)

```typescript
			}
			const pending = invoke<boolean>(
				"octavius_dispatch",
				snapshotArgs(dispatchArgs),
				classification,
			);
```

Other UI files and first literal locations

[native-content-driver.ts:481](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L481)

### `octavius_dispatch_fenced`

Native definition

[dispatch.rs:920–928](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L920-L928)

```rust
pub(crate) fn octavius_dispatch_fenced(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    transaction_id: String,
    expected_fence: octavius_app::dispatch_fenced::RevisionFence,
    command: serde_json::Value,
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope> {
```

Representative UI literal reference

[native-content-driver.ts:548–553](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L548-L553)

```typescript
				try {
					const pending = invokeNative<FencedDispatchResponse>(
						"octavius_dispatch_fenced",
						fencedPayload,
					);
					if (!pending) return { status: "offShell" };
```

Other UI files and first literal locations

[native-content-driver.ts:550](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L550)

### `octavius_dispatch_batch_fenced`

Native definition

[dispatch.rs:835–841](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L835-L841)

```rust
pub(crate) fn octavius_dispatch_batch_fenced(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    transaction_id: String,
    expected_fence: octavius_app::dispatch_fenced::RevisionFence,
    commands: Vec<serde_json::Value>,
) -> Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope> {
```

Representative UI literal reference

[native-content-driver.ts:635–640](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L635-L640)

```typescript
				let applied: boolean | null = null;
				try {
					const result = await invokeNative<FencedDispatchResponse>("octavius_dispatch_batch_fenced", {
						transactionId, expectedFence: base, commands: routable,
					});
					if (!result) return null;
```

Other UI files and first literal locations

[native-content-driver.ts:637](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L637)

### `octavius_project_envelope`

Native definition

[dispatch.rs:876–878](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L876-L878)

```rust
pub(crate) fn octavius_project_envelope(
    state: State<'_, AppState>,
) -> Result<octavius_app::dispatch_fenced::ProjectEnvelope, crate::error_envelope::CommandErrorEnvelope> {
```

Representative UI literal reference

[native-content-driver.ts:490–495](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L490-L495)

```typescript
		},
		getProjectEnvelope: () => {
			const pending = invokeNative<ProjectEnvelope>("octavius_project_envelope");
			return pending ?? Promise.resolve(null);
		},
		transactionStatus: (transactionId) => {
```

Other UI files and first literal locations

[native-content-driver.ts:492](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L492)

### `octavius_transaction_status`

Native definition

[dispatch.rs:885–890](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L885-L890)

```rust
pub(crate) fn octavius_transaction_status(
    state: State<'_, AppState>,
    transaction_id: String,
    expected_fence: Option<octavius_app::dispatch_fenced::RevisionFence>,
    commands: Option<Vec<serde_json::Value>>,
) -> Result<octavius_app::dispatch_fenced::ReceiptLookup, crate::error_envelope::CommandErrorEnvelope> {
```

Representative UI literal reference

[native-content-driver.ts:494–499](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L494-L499)

```typescript
		},
		transactionStatus: (transactionId) => {
			const pending = invokeNative<ReceiptLookup>("octavius_transaction_status", {
				transactionId,
			});
			return pending ?? Promise.resolve(null);
```

Other UI files and first literal locations

[native-content-driver.ts:496](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L496)

### `octavius_undo`

Native definition

[dispatch.rs:451](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L451)

```rust
pub(crate) fn octavius_undo(app: tauri::AppHandle, state: State<'_, AppState>) -> bool {
```

Representative UI literal reference

[native-history-client.ts:67–72](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L67-L72)

```typescript

	return {
		undo: () => settle(invoke<boolean>("octavius_undo")),

		redo: () => settle(invoke<boolean>("octavius_redo")),

```

Other UI files and first literal locations

[native-history-client.ts:69](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L69)

### `octavius_redo`

Native definition

[dispatch.rs:470](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L470)

```rust
pub(crate) fn octavius_redo(app: tauri::AppHandle, state: State<'_, AppState>) -> bool {
```

Representative UI literal reference

[native-history-client.ts:69–74](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L69-L74)

```typescript
		undo: () => settle(invoke<boolean>("octavius_undo")),

		redo: () => settle(invoke<boolean>("octavius_redo")),

		undoRedoState: async () => {
			const state = await settle(
```

Other UI files and first literal locations

[native-history-client.ts:71](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L71)

### `octavius_batch_begin`

Native definition

[dispatch.rs:492](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L492)

```rust
pub(crate) fn octavius_batch_begin(state: State<'_, AppState>) {
```

Representative UI literal reference

[native-content-driver.ts:670–675](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L670-L675)

```typescript
		},
		batchBegin: () => {
			const pending = invoke<null>("octavius_batch_begin", undefined, {
				priority: "critical",
			});
			return pending ?? Promise.resolve(null);
```

Other UI files and first literal locations

[native-content-driver.ts:672](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L672)

### `octavius_batch_end`

Native definition

[dispatch.rs:502](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L502)

```rust
pub(crate) fn octavius_batch_end(app: tauri::AppHandle, state: State<'_, AppState>) {
```

Representative UI literal reference

[native-content-driver.ts:677–682](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L677-L682)

```typescript
		batchEnd: () => {
			confirmedFence = null;
			const pending = invoke<null>("octavius_batch_end", undefined, {
				priority: "critical",
				allowReservedCriticalSlot: true,
			});
```

Other UI files and first literal locations

[native-content-driver.ts:679](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L679)

### `octavius_batch_cancel`

Native definition

[dispatch.rs:524](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L524)

```rust
pub(crate) fn octavius_batch_cancel(app: tauri::AppHandle, state: State<'_, AppState>, restore: bool) {
```

Representative UI literal reference

[native-content-driver.ts:686–691](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L686-L691)

```typescript
			confirmedFence = null;
			const pending = invoke<null>(
				"octavius_batch_cancel",
				{ restore },
				{ priority: "critical", allowReservedCriticalSlot: true },
			);
```

Other UI files and first literal locations

[native-content-driver.ts:688](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L688)

### `octavius_undo_redo_state`

Native definition

[dispatch.rs:815](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L815)

```rust
pub(crate) fn octavius_undo_redo_state(state: State<'_, AppState>) -> UndoRedoState {
```

Representative UI literal reference

[native-history-client.ts:73–78](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L73-L78)

```typescript
		undoRedoState: async () => {
			const state = await settle(
				invoke<NativeUndoRedoState>("octavius_undo_redo_state"),
			);
			if (!state) return null;
			return { canUndo: state.can_undo, canRedo: state.can_redo };
```

Other UI files and first literal locations

[native-history-client.ts:75](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L75)

### `octavius_clipboard_copy`

Native definition

[dispatch.rs:582](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L582)

```rust
pub(crate) fn octavius_clipboard_copy(state: State<'_, AppState>, clip_ids: Vec<String>) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:693–698](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L693-L698)

```typescript
		},
		copyToClipboard: (clipIds) => {
			const pending = invoke<boolean>("octavius_clipboard_copy", { clipIds });
			return pending ?? Promise.resolve(null);
		},
		pasteFromClipboard: (playheadMs) => {
```

Other UI files and first literal locations

[native-content-driver.ts:695](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L695)

### `octavius_clipboard_paste`

Native definition

[dispatch.rs:589–593](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L589-L593)

```rust
pub(crate) fn octavius_clipboard_paste(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    playhead_ms: Option<f64>,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:697–702](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L697-L702)

```typescript
		},
		pasteFromClipboard: (playheadMs) => {
			const pending = invoke<boolean>("octavius_clipboard_paste", { playheadMs });
			return pending ?? Promise.resolve(null);
		},
		keyframeAdd: (args) => {
```

Other UI files and first literal locations

[native-content-driver.ts:699](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L699)

### `octavius_clipboard_cut`

Native definition

[dispatch.rs:605–609](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L605-L609)

```rust
pub(crate) fn octavius_clipboard_cut(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_ids: Vec<String>,
) -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_effect_copy`

Native definition

[dispatch.rs:619](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L619)

```rust
pub(crate) fn octavius_effect_copy(state: State<'_, AppState>, clip_id: String, effect_ids: Vec<String>) -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_effect_copy_all`

Native definition

[dispatch.rs:628](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L628)

```rust
pub(crate) fn octavius_effect_copy_all(state: State<'_, AppState>, clip_id: String) -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_effect_paste`

Native definition

[dispatch.rs:634](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L634)

```rust
pub(crate) fn octavius_effect_paste(app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String) -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_keyframe_add`

Native definition

[dispatch.rs:640–649](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L640-L649)

```rust
pub(crate) fn octavius_keyframe_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    time_ms: f64,
    value: serde_json::Value,
    interpolation: Option<String>,
    keyframe_id: Option<String>,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:701–706](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L701-L706)

```typescript
		},
		keyframeAdd: (args) => {
			const pending = invoke<boolean>("octavius_keyframe_add", {
				clipId: args.clipId,
				property: args.property,
				timeMs: args.timeMs,
```

Other UI files and first literal locations

[native-content-driver.ts:703](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L703)

### `octavius_keyframe_update`

Native definition

[dispatch.rs:666–674](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L666-L674)

```rust
pub(crate) fn octavius_keyframe_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    keyframe_id: String,
    value: Option<serde_json::Value>,
    interpolation: Option<String>,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:712–717](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L712-L717)

```typescript
		},
		keyframeUpdate: (args) => {
			const pending = invoke<boolean>("octavius_keyframe_update", {
				clipId: args.clipId,
				property: args.property,
				keyframeId: args.keyframeId,
```

Other UI files and first literal locations

[native-content-driver.ts:714](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L714)

### `octavius_keyframe_remove`

Native definition

[dispatch.rs:690–696](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L690-L696)

```rust
pub(crate) fn octavius_keyframe_remove(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    keyframe_id: String,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:722–727](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L722-L727)

```typescript
		},
		keyframeRemove: (args) => {
			const pending = invoke<boolean>("octavius_keyframe_remove", {
				clipId: args.clipId,
				property: args.property,
				keyframeId: args.keyframeId,
```

Other UI files and first literal locations

[native-content-driver.ts:724](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L724)

### `octavius_keyframe_move`

Native definition

[dispatch.rs:710–717](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L710-L717)

```rust
pub(crate) fn octavius_keyframe_move(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    keyframe_id: String,
    time_ms: f64,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:731–736](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L731-L736)

```typescript
		keyframeMove: (args) => {
			const pending = invoke<boolean>(
				"octavius_keyframe_move",
				{
					clipId: args.clipId,
					property: args.property,
```

Other UI files and first literal locations

[native-content-driver.ts:733](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L733)

### `octavius_mask_add`

Native definition

[dispatch.rs:732–738](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L732-L738)

```rust
pub(crate) fn octavius_mask_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    mask: serde_json::Value,
    effect_id: Option<String>,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:747–752](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L747-L752)

```typescript
		},
		maskAdd: (args) => {
			const pending = invoke<boolean>("octavius_mask_add", {
				clipId: args.clipId,
				mask: args.mask as Record<string, unknown>,
				effectId: args.effectId ?? null,
```

Other UI files and first literal locations

[native-content-driver.ts:749](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L749)

### `octavius_mask_update`

Native definition

[dispatch.rs:752–759](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L752-L759)

```rust
pub(crate) fn octavius_mask_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    mask_id: String,
    mask: serde_json::Value,
    effect_id: Option<String>,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:756–761](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L756-L761)

```typescript
		maskUpdate: (args) => {
			const pending = invoke<boolean>(
				"octavius_mask_update",
				{
					clipId: args.clipId,
					maskId: args.maskId,
```

Other UI files and first literal locations

[native-content-driver.ts:758](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L758)

### `octavius_mask_remove`

Native definition

[dispatch.rs:774–780](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L774-L780)

```rust
pub(crate) fn octavius_mask_remove(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    mask_id: String,
    effect_id: Option<String>,
) -> bool {
```

Representative UI literal reference

[native-content-driver.ts:772–777](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L772-L777)

```typescript
		},
		maskRemove: (args) => {
			const pending = invoke<boolean>("octavius_mask_remove", {
				clipId: args.clipId,
				maskId: args.maskId,
				effectId: args.effectId ?? null,
```

Other UI files and first literal locations

[native-content-driver.ts:774](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L774)

### `octavius_shape_add`

Native definition

[dispatch.rs:795–800](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L795-L800)

```rust
pub(crate) fn octavius_shape_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip: serde_json::Value,
    track_id: Option<String>,
) -> Result<bool, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_track_mask`

Native definition

[dispatch.rs:329–333](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L329-L333)

```rust
pub(crate) async fn octavius_track_mask(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    payload: serde_json::Value,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-mask-tracking-client.ts:115–120](../../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L115-L120)

```typescript
				: null;
			const pending =
				invoke<NativeMaskTrackResult>("octavius_track_mask", {
					// The command signature is `(state, payload: Value)`, so the
					// request must arrive under the `payload` key — a flat argument
					// object is rejected by Tauri's arg parser.
```

Other UI files and first literal locations

[native-mask-tracking-client.ts:117](../../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L117)

### `octavius_track_mask_cancel`

Native definition

[dispatch.rs:428–431](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L428-L431)

```rust
pub(crate) fn octavius_track_mask_cancel(
    state: tauri::State<'_, AppState>,
    request_id: String,
) -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/export

### `octavius_export_start`

Native definition

[export.rs:879–899](../../apps/desktop/src-tauri/src/commands/export.rs#L879-L899)

```rust
pub(crate) fn octavius_export_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    output_path: String,
    asset_dir: String,
    fps: u32,
    // Exact rational rate (EA-02). Absent on legacy clients → derived from
    // `fps`/`config`/the frozen project sequence timebase.
    fps_num: Option<u32>,
    fps_den: Option<u32>,
    width: u32,
    height: u32,
    container: Option<String>,
    codec: Option<String>,
    audio_codec: Option<String>,
    quality: Option<String>,
    range_in_ms: Option<f64>,
    range_out_ms: Option<f64>,
    config: Option<ner_protocol::export_config::ExportConfiguration>,
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
```

Representative UI literal reference

[export-client.ts:182–187](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L182-L187)

```typescript

export function startExport(args: StartExportArgs, invoke: NativeInvoke = invokeNative): Promise<string | null> {
  return settle(invoke<string>("octavius_export_start", { ...args }));
}

export function cancelExport(jobId: string, invoke: NativeInvoke = invokeNative): Promise<boolean> {
```

Other UI files and first literal locations

[export-client.ts:184](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L184), [tauri-export-adapter.ts:172](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L172)

### `octavius_export_capabilities`

Native definition

[export.rs:1479–1480](../../apps/desktop/src-tauri/src/commands/export.rs#L1479-L1480)

```rust
pub(crate) fn octavius_export_capabilities(
) -> Result<ner_muxer::capabilities::CapabilitiesSnapshot, String> {
```

Representative UI literal reference

[export-client.ts:170–175](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L170-L175)

```typescript

export function fetchCapabilities(invoke: NativeInvoke = invokeNative): Promise<ExportCapabilities | null> {
  return settle(invoke<unknown>("octavius_export_capabilities")).then((raw) =>
    raw === null ? null : coerceCapabilities(raw),
  );
}
```

Other UI files and first literal locations

[export-client.ts:172](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L172)

### `octavius_export_status`

Native definition

[export.rs:1512](../../apps/desktop/src-tauri/src/commands/export.rs#L1512)

```rust
pub(crate) fn octavius_export_status(state: State<'_, AppState>) -> Vec<ExportJob> {
```

Representative UI literal reference

[export-client.ts:176–181](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L176-L181)

```typescript

export function fetchExportStatus(invoke: NativeInvoke = invokeNative): Promise<ExportJobWire[]> {
  return settle(invoke<unknown>("octavius_export_status")).then((raw) =>
    Array.isArray(raw) ? (raw as ExportJobWire[]) : [],
  );
}
```

Other UI files and first literal locations

[export-client.ts:178](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L178), [tauri-export-adapter.ts:215](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L215)

### `octavius_export_cancel`

Native definition

[export.rs:1487](../../apps/desktop/src-tauri/src/commands/export.rs#L1487)

```rust
pub(crate) fn octavius_export_cancel(state: State<'_, AppState>, job_id: String) -> bool {
```

Representative UI literal reference

[export-client.ts:186–191](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L186-L191)

```typescript

export function cancelExport(jobId: string, invoke: NativeInvoke = invokeNative): Promise<boolean> {
  return settle(invoke<boolean>("octavius_export_cancel", { jobId })).then((ok) => ok === true);
}

export interface PreviewFrame {
```

Other UI files and first literal locations

[export-client.ts:188](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L188), [tauri-export-adapter.ts:258](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L258)

### `octavius_export_clear`

Native definition

[export.rs:1518](../../apps/desktop/src-tauri/src/commands/export.rs#L1518)

```rust
pub(crate) fn octavius_export_clear(state: State<'_, AppState>) {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_export_save`

Native definition

[export.rs:1536–1540](../../apps/desktop/src-tauri/src/commands/export.rs#L1536-L1540)

```rust
pub(crate) fn octavius_export_save(
    state: State<'_, AppState>,
    job_id: String,
    suggested_name: String,
) -> Result<Option<String>, String> {
```

Representative UI literal reference

[download-progress-modal.tsx:52–57](../../apps/editor-ui/src/features/editor/download-progress-modal.tsx#L52-L57)

```tsx
    if (output.jobId) {
      const pending = invokeNative<string | null>(
        "octavius_export_save",
        { jobId: output.jobId, suggestedName: "exported-video.mp4" },
        // The dialog waits on the user; the invoke timeout must not.
        { timeoutMs: 0 },
```

Other UI files and first literal locations

[download-progress-modal.tsx:54](../../apps/editor-ui/src/features/editor/download-progress-modal.tsx#L54)

## commands/mask_intel

### `octavius_mask_segment_frame`

Native definition

[mask_intel.rs:85–92](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L85-L92)

```rust
pub(crate) async fn octavius_mask_segment_frame(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: Option<String>,
    mask_id: Option<String>,
    time_ms: Option<f64>,
    prompts: Vec<PromptInput>,
) -> Result<SegmentFrameResponse, String> {
```

Representative UI literal reference

[object-selection-overlay.tsx:89–94](../../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L89-L94)

```tsx
        matteR8?: number[];
        contourPoints?: [number, number][];
      }>("octavius_mask_segment_frame", {
        clipId: objectSelectionClipId,
        maskId: null,
        timeMs: playheadTime,
```

Other UI files and first literal locations

[object-selection-overlay.tsx:91](../../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L91), [mask-intelligent-controls.tsx:70](../../apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx#L70)

### `octavius_mask_refine_matte`

Native definition

[mask_intel.rs:220–222](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L220-L222)

```rust
pub(crate) fn octavius_mask_refine_matte(
    input: MatteRefineInput,
) -> Result<Vec<u8>, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mask_track_sequence`

Native definition

[mask_intel.rs:339–343](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L339-L343)

```rust
pub(crate) async fn octavius_mask_track_sequence(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    input: TrackSequenceInput,
) -> Result<TrackSequenceResponse, String> {
```

Representative UI literal reference

[mask-tracking-run.ts:338–343](../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L338-L343)

```typescript
			matteSetId: string;
			matteVersion: number;
		}>("octavius_mask_track_sequence", {
			input: {
				requestId: reqId,
				clipId,
```

Other UI files and first literal locations

[mask-tracking-run.ts:340](../../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L340)

### `octavius_mask_invalidate_range`

Native definition

[mask_intel.rs:727–732](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L727-L732)

```rust
pub(crate) fn octavius_mask_invalidate_range(
    state: State<'_, AppState>,
    mask_id: String,
    from_micros: i64,
    direction: Option<String>,
) -> usize {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/mattes

### `octavius_matte_stage_begin`

Native definition

[mattes.rs:372–382](../../apps/desktop/src-tauri/src/commands/mattes.rs#L372-L382)

```rust
pub(crate) fn octavius_matte_stage_begin(
    state: State<'_, AppState>,
    set_id: String,
    version: u32,
    width: u32,
    height: u32,
    format: Option<String>,
    fps: f64,
    total_frames: u32,
    expected_pts_us: Vec<i64>,
) -> Result<MatteStageBegin, String> {
```

Representative UI literal reference

[matte-stage-client.ts:248–253](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L248-L253)

```typescript
    return { setId: plan.setId, version: plan.version, frameCount: 0 };
  }
  const begin = invokeNative<MatteStageBeginResult>("octavius_matte_stage_begin", {
    setId: plan.setId,
    version: plan.version,
    width: plan.width,
```

Other UI files and first literal locations

[matte-stage-client.ts:250](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L250)

### `octavius_matte_stage_append`

Native definition

[mattes.rs:387–392](../../apps/desktop/src-tauri/src/commands/mattes.rs#L387-L392)

```rust
pub(crate) fn octavius_matte_stage_append(
    state: State<'_, AppState>,
    staging_id: String,
    pts_us: i64,
    data_base64: String,
) -> Result<usize, String> {
```

Representative UI literal reference

[matte-stage-client.ts:288–293](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L288-L293)

```typescript
          );
        }
        const append = invokeNative<number>("octavius_matte_stage_append", {
          stagingId: session.staging_id,
          ptsUs: request.ptsUs,
          dataBase64: bytesToBase64(alpha),
```

Other UI files and first literal locations

[matte-stage-client.ts:290](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L290)

### `octavius_matte_stage_finish`

Native definition

[mattes.rs:400–403](../../apps/desktop/src-tauri/src/commands/mattes.rs#L400-L403)

```rust
pub(crate) fn octavius_matte_stage_finish(
    state: State<'_, AppState>,
    staging_id: String,
) -> Result<MatteStageFinished, String> {
```

Representative UI literal reference

[matte-stage-client.ts:297–302](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L297-L302)

```typescript
      }
    }
    const finish = invokeNative<MatteStageFinishedResult>("octavius_matte_stage_finish", {
      stagingId: session.staging_id,
    });
    if (!finish) throw new Error("Native matte staging is unavailable");
```

Other UI files and first literal locations

[matte-stage-client.ts:299](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L299)

### `octavius_matte_stage_abort`

Native definition

[mattes.rs:418–421](../../apps/desktop/src-tauri/src/commands/mattes.rs#L418-L421)

```rust
pub(crate) fn octavius_matte_stage_abort(
    state: State<'_, AppState>,
    staging_id: String,
) -> Result<bool, String> {
```

Representative UI literal reference

[matte-preview-stager.ts:82–87](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L82-L87)

```typescript
	stage: stageMatteSetPlan,
	abortSession: (stagingId) =>
		invokeNative<boolean>("octavius_matte_stage_abort", { stagingId }) as never,
	sync: (force) => invokeNative<boolean>("octavius_matte_preview_sync", { force }) as never,
	refreshPreview: () => {
		void import("../../player/native-preview-scrub").then(
```

Other UI files and first literal locations

[matte-preview-stager.ts:84](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L84), [matte-stage-client.ts:228](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L228)

### `octavius_matte_preview_sync`

Native definition

[mattes.rs:410–413](../../apps/desktop/src-tauri/src/commands/mattes.rs#L410-L413)

```rust
pub(crate) fn octavius_matte_preview_sync(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<bool, String> {
```

Representative UI literal reference

[matte-preview-stager.ts:83–88](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L83-L88)

```typescript
	abortSession: (stagingId) =>
		invokeNative<boolean>("octavius_matte_stage_abort", { stagingId }) as never,
	sync: (force) => invokeNative<boolean>("octavius_matte_preview_sync", { force }) as never,
	refreshPreview: () => {
		void import("../../player/native-preview-scrub").then(
			(scrub) => scrub.refreshNativePreviewNow({ hardCancel: false, reason: "revision" }),
```

Other UI files and first literal locations

[matte-preview-stager.ts:85](../../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L85)

## commands/mds

### `octavius_mds_start`

Native definition

[mds.rs:24–33](../../apps/desktop/src-tauri/src/commands/mds.rs#L24-L33)

```rust
pub(crate) fn octavius_mds_start(
    app: tauri::AppHandle,
    output_root: Option<String>,
    profile: Option<String>,
    scenario_id: Option<String>,
    auto_idle_throttle: Option<bool>,
    deep_window_ms: Option<u64>,
    event_buffer_capacity: Option<usize>,
    capture_visual_state: Option<bool>,
) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_stop`

Native definition

[mds.rs:61](../../apps/desktop/src-tauri/src/commands/mds.rs#L61)

```rust
pub(crate) fn octavius_mds_stop(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_pause`

Native definition

[mds.rs:72](../../apps/desktop/src-tauri/src/commands/mds.rs#L72)

```rust
pub(crate) fn octavius_mds_pause(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_resume`

Native definition

[mds.rs:80](../../apps/desktop/src-tauri/src/commands/mds.rs#L80)

```rust
pub(crate) fn octavius_mds_resume(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_flush`

Native definition

[mds.rs:89](../../apps/desktop/src-tauri/src/commands/mds.rs#L89)

```rust
pub(crate) fn octavius_mds_flush(timeout_ms: Option<u64>) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_mark`

Native definition

[mds.rs:107–110](../../apps/desktop/src-tauri/src/commands/mds.rs#L107-L110)

```rust
pub(crate) fn octavius_mds_mark(
    label: String,
    detail: Option<String>,
) -> Result<bool, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_annotate`

Native definition

[mds.rs:117–120](../../apps/desktop/src-tauri/src/commands/mds.rs#L117-L120)

```rust
pub(crate) fn octavius_mds_annotate(
    label: String,
    detail: Option<String>,
) -> Result<bool, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_snapshot`

Native definition

[mds.rs:128](../../apps/desktop/src-tauri/src/commands/mds.rs#L128)

```rust
pub(crate) fn octavius_mds_snapshot(reason: Option<String>) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_request_deep`

Native definition

[mds.rs:135](../../apps/desktop/src-tauri/src/commands/mds.rs#L135)

```rust
pub(crate) fn octavius_mds_request_deep(duration_ms: Option<u64>) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_status`

Native definition

[mds.rs:144](../../apps/desktop/src-tauri/src/commands/mds.rs#L144)

```rust
pub(crate) fn octavius_mds_status() -> serde_json::Value {
```

Representative UI literal reference

[mds-client.ts:244–249](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L244-L249)

```typescript
		session_id?: string;
		effective_profile?: string;
	}>("octavius_mds_status");
	if (!pending) return Promise.resolve();
	lastStatusRefreshAt = Date.now();
	refreshInFlight = pending
```

Other UI files and first literal locations

[mds-client.ts:246](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L246)

### `octavius_mds_alloc_ids`

Native definition

[mds.rs:157](../../apps/desktop/src-tauri/src/commands/mds.rs#L157)

```rust
pub(crate) fn octavius_mds_alloc_ids() -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_alloc_span`

Native definition

[mds.rs:166](../../apps/desktop/src-tauri/src/commands/mds.rs#L166)

```rust
pub(crate) fn octavius_mds_alloc_span() -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_clock_sync`

Native definition

[mds.rs:97](../../apps/desktop/src-tauri/src/commands/mds.rs#L97)

```rust
pub(crate) fn octavius_mds_clock_sync() -> serde_json::Value {
```

Representative UI literal reference

[mds-client.ts:216–221](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L216-L221)

```typescript
async function syncClock(): Promise<void> {
	const pending = rawInvoke<{ mds_mono_ns: number; wall_ms: number; active: boolean }>(
		"octavius_mds_clock_sync",
	);
	if (!pending) return;
	const p0 = perfNowNs();
```

Other UI files and first literal locations

[mds-client.ts:218](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L218)

### `octavius_mds_record_events`

Native definition

[mds.rs:176–178](../../apps/desktop/src-tauri/src/commands/mds.rs#L176-L178)

```rust
pub(crate) fn octavius_mds_record_events(
    events: Vec<serde_json::Value>,
) -> serde_json::Value {
```

Representative UI literal reference

[mds-client.ts:351–356](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L351-L356)

```typescript
	const events = batch.map(serializeEvent);
	const pending = rawInvoke<{ accepted?: number; rejected?: number }>(
		"octavius_mds_record_events",
		{ events },
	);
	if (!pending) {
```

Other UI files and first literal locations

[mds-client.ts:353](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L353)

### `octavius_mds_record_interaction`

Native definition

[mds.rs:187–190](../../apps/desktop/src-tauri/src/commands/mds.rs#L187-L190)

```rust
pub(crate) fn octavius_mds_record_interaction(
    kind: String,
    event: Option<serde_json::Value>,
) -> serde_json::Value {
```

Representative UI literal reference

[mds-client.ts:767–772](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L767-L772)

```typescript
	if (now - lastPointerMoveSentAt < POINTER_MOVE_THROTTLE_MS) return;
	lastPointerMoveSentAt = now;
	const pending = rawInvoke("octavius_mds_record_interaction", {
		kind: "pointer_move",
		event: null,
	});
```

Other UI files and first literal locations

[mds-client.ts:729](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L729)

### `octavius_mds_note_runtime_activity`

Native definition

[mds.rs:220](../../apps/desktop/src-tauri/src/commands/mds.rs#L220)

```rust
pub(crate) fn octavius_mds_note_runtime_activity() -> bool {
```

Representative UI literal reference

[mds-client.ts:776–781](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L776-L781)

```typescript
export function noteMdsRuntimeActivity(): void {
	if (!active) return;
	const pending = rawInvoke("octavius_mds_note_runtime_activity");
	if (pending) void pending.catch(() => {});
}

```

Other UI files and first literal locations

[mds-client.ts:778](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L778)

### `octavius_mds_record_visual_state`

Native definition

[mds.rs:232–234](../../apps/desktop/src-tauri/src/commands/mds.rs#L232-L234)

```rust
pub(crate) fn octavius_mds_record_visual_state(
    record: serde_json::Value,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[mds-client.ts:782–787](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L782-L787)

```typescript
export function mdsRecordVisualState(record: Record<string, unknown>): Promise<unknown> {
	if (!active) return Promise.resolve({ accepted: false, reason: "inactive" });
	const pending = rawInvoke<unknown>("octavius_mds_record_visual_state", { record });
	if (!pending) return Promise.resolve({ accepted: false, reason: "no_shell" });
	return pending.catch((error) => ({
		accepted: false,
```

Other UI files and first literal locations

[mds-client.ts:784](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L784)

### `octavius_mds_analyze`

Native definition

[mds.rs:243](../../apps/desktop/src-tauri/src/commands/mds.rs#L243)

```rust
pub(crate) fn octavius_mds_analyze(dir: String) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_registry`

Native definition

[mds.rs:251](../../apps/desktop/src-tauri/src/commands/mds.rs#L251)

```rust
pub(crate) fn octavius_mds_registry() -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_mds_self_check`

Native definition

[mds.rs:267–269](../../apps/desktop/src-tauri/src/commands/mds.rs#L267-L269)

```rust
pub(crate) fn octavius_mds_self_check(
    output_root: Option<String>,
) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/media

### `octavius_probe_media`

Native definition

[media.rs:141](../../apps/desktop/src-tauri/src/commands/media.rs#L141)

```rust
pub(crate) async fn octavius_probe_media(path: String) -> ProbeResult {
```

Representative UI literal reference

[native-media-client.ts:173–178](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L173-L178)

```typescript
		// `path: String` needs no renaming (single word).
		probeMedia: (path: string) =>
			settle(invoke<NativeProbeResult>("octavius_probe_media", { path })),

		importMedia: (path: string) =>
			settle(invoke<NativeImportResult>("octavius_import_media", { path })),
```

Other UI files and first literal locations

[native-media-client.ts:175](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L175)

### `octavius_pick_media`

Native definition

[media.rs:220](../../apps/desktop/src-tauri/src/commands/media.rs#L220)

```rust
pub(crate) fn octavius_pick_media() -> Option<String> {
```

Representative UI literal reference

[native-media-client.ts:166–171](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L166-L171)

```typescript
		pickMedia: () =>
			settle(
				invoke<string | null>("octavius_pick_media", undefined, {
					timeoutMs: 0,
				}),
			),
```

Other UI files and first literal locations

[native-media-client.ts:168](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L168)

### `octavius_assets_init`

Native definition

[media.rs:241](../../apps/desktop/src-tauri/src/commands/media.rs#L241)

```rust
pub(crate) fn octavius_assets_init(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<String, String> {
```

Representative UI literal reference

[native-media-client.ts:196–201](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L196-L201)

```typescript
			),

		assetsInit: () => settle(invoke<string>("octavius_assets_init")),

		ingestBlobStart: (fileName: string) =>
			settle(invoke<string>("octavius_ingest_blob_start", { fileName })),
```

Other UI files and first literal locations

[native-media-client.ts:198](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L198)

### `octavius_import_media`

Native definition

[media.rs:646–649](../../apps/desktop/src-tauri/src/commands/media.rs#L646-L649)

```rust
pub(crate) async fn octavius_import_media(
    app: tauri::AppHandle,
    path: String,
) -> Result<ImportResult, String> {
```

Representative UI literal reference

[native-media-client.ts:176–181](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L176-L181)

```typescript

		importMedia: (path: string) =>
			settle(invoke<NativeImportResult>("octavius_import_media", { path })),

		prepareRelinkMedia: (path: string, expectedEpoch: string) =>
			settle(invoke<NativeImportResult>("octavius_prepare_relink_media", { path, expectedEpoch })),
```

Other UI files and first literal locations

[native-media-client.ts:178](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L178)

### `octavius_prepare_relink_media`

Native definition

[media.rs:728–732](../../apps/desktop/src-tauri/src/commands/media.rs#L728-L732)

```rust
pub(crate) async fn octavius_prepare_relink_media(
    app: tauri::AppHandle,
    path: String,
    expected_epoch: uuid::Uuid,
) -> Result<PreparedRelinkResult, String> {
```

Representative UI literal reference

[native-media-client.ts:179–184](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L179-L184)

```typescript

		prepareRelinkMedia: (path: string, expectedEpoch: string) =>
			settle(invoke<NativeImportResult>("octavius_prepare_relink_media", { path, expectedEpoch })),

		cancelImport: () =>
			settle(invoke<void>("octavius_cancel_import")).then(() => undefined),
```

Other UI files and first literal locations

[native-media-client.ts:181](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L181)

### `octavius_cancel_import`

Native definition

[media.rs:790](../../apps/desktop/src-tauri/src/commands/media.rs#L790)

```rust
pub(crate) fn octavius_cancel_import(state: State<'_, AppState>) {
```

Representative UI literal reference

[native-media-client.ts:182–187](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L182-L187)

```typescript

		cancelImport: () =>
			settle(invoke<void>("octavius_cancel_import")).then(() => undefined),

		getMedia: () => settle(invoke<NativeMediaRow[]>("octavius_get_media")),

```

Other UI files and first literal locations

[native-media-client.ts:184](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L184)

### `octavius_extract_audio`

Native definition

[media.rs:1158–1163](../../apps/desktop/src-tauri/src/commands/media.rs#L1158-L1163)

```rust
pub(crate) async fn octavius_extract_audio(
    app: tauri::AppHandle,
    path: String,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
) -> Result<ImportResult, String> {
```

Representative UI literal reference

[native-media-client.ts:189–194](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L189-L194)

```typescript
		extractAudio: (path: string, inMs?: number, outMs?: number) =>
			settle(
				invoke<NativeImportResult>("octavius_extract_audio", {
					path,
					inMs,
					outMs,
```

Other UI files and first literal locations

[native-media-client.ts:191](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L191)

### `octavius_ingest_blob_start`

Native definition

[media.rs:835](../../apps/desktop/src-tauri/src/commands/media.rs#L835)

```rust
pub(crate) fn octavius_ingest_blob_start(state: State<'_, AppState>, file_name: String) -> Result<String, String> {
```

Representative UI literal reference

[native-media-client.ts:199–204](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L199-L204)

```typescript

		ingestBlobStart: (fileName: string) =>
			settle(invoke<string>("octavius_ingest_blob_start", { fileName })),

		// `upload_id`/`chunk_base64` on Rust; camelCase from JS.
		ingestBlobChunk: (uploadId: string, chunkBase64: string) =>
```

Other UI files and first literal locations

[native-media-client.ts:201](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L201)

### `octavius_ingest_blob_chunk`

Native definition

[media.rs:891–895](../../apps/desktop/src-tauri/src/commands/media.rs#L891-L895)

```rust
pub(crate) fn octavius_ingest_blob_chunk(
    state: State<'_, AppState>,
    upload_id: String,
    chunk_base64: String,
) -> Result<u64, String> {
```

Representative UI literal reference

[native-media-client.ts:204–209](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L204-L209)

```typescript
		ingestBlobChunk: (uploadId: string, chunkBase64: string) =>
			settle(
				invoke<number>("octavius_ingest_blob_chunk", { uploadId, chunkBase64 }),
			),

		ingestBlobAbort: (uploadId: string) =>
```

Other UI files and first literal locations

[native-media-client.ts:206](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L206)

### `octavius_ingest_blob_abort`

Native definition

[media.rs:918](../../apps/desktop/src-tauri/src/commands/media.rs#L918)

```rust
pub(crate) fn octavius_ingest_blob_abort(state: State<'_, AppState>, upload_id: String) -> Result<bool, String> {
```

Representative UI literal reference

[native-media-client.ts:208–213](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L208-L213)

```typescript

		ingestBlobAbort: (uploadId: string) =>
			settle(invoke<boolean>("octavius_ingest_blob_abort", { uploadId })),

		ingestBlobFinish: (uploadId: string) =>
			settle(
```

Other UI files and first literal locations

[native-media-client.ts:210](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L210)

### `octavius_ingest_blob_finish`

Native definition

[media.rs:979–982](../../apps/desktop/src-tauri/src/commands/media.rs#L979-L982)

```rust
pub(crate) async fn octavius_ingest_blob_finish(
    app: tauri::AppHandle,
    upload_id: String,
) -> Result<ImportResult, String> {
```

Representative UI literal reference

[native-media-client.ts:212–217](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L212-L217)

```typescript
		ingestBlobFinish: (uploadId: string) =>
			settle(
				invoke<NativeImportResult>("octavius_ingest_blob_finish", { uploadId }),
			),
		ingestBlobStatus: (uploadId: string) =>
			settle(invoke<NativeBlobFinishStatus>("octavius_ingest_blob_status", { uploadId })),
```

Other UI files and first literal locations

[native-media-client.ts:214](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L214)

### `octavius_ingest_blob_status`

Native definition

[media.rs:1069–1071](../../apps/desktop/src-tauri/src/commands/media.rs#L1069-L1071)

```rust
pub(crate) fn octavius_ingest_blob_status(
    state: State<'_, AppState>, upload_id: String,
) -> crate::models::BlobFinishStatus {
```

Representative UI literal reference

[native-media-client.ts:215–220](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L215-L220)

```typescript
			),
		ingestBlobStatus: (uploadId: string) =>
			settle(invoke<NativeBlobFinishStatus>("octavius_ingest_blob_status", { uploadId })),
	};
}

```

Other UI files and first literal locations

[native-media-client.ts:217](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L217)

### `octavius_drop_media`

Native definition

[media.rs:1457–1461](../../apps/desktop/src-tauri/src/commands/media.rs#L1457-L1461)

```rust
pub(crate) fn octavius_drop_media(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    intent: serde_json::Value,
) -> Result<DropMediaResult, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_get_media`

Native definition

[media.rs:1496](../../apps/desktop/src-tauri/src/commands/media.rs#L1496)

```rust
pub(crate) fn octavius_get_media(state: State<'_, AppState>) -> Vec<MediaRowView> {
```

Representative UI literal reference

[native-media-client.ts:184–189](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L184-L189)

```typescript
			settle(invoke<void>("octavius_cancel_import")).then(() => undefined),

		getMedia: () => settle(invoke<NativeMediaRow[]>("octavius_get_media")),


		extractAudio: (path: string, inMs?: number, outMs?: number) =>
```

Other UI files and first literal locations

[native-media-client.ts:186](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L186)

### `octavius_media_slot_metrics`

Native definition

[media.rs:1516](../../apps/desktop/src-tauri/src/commands/media.rs#L1516)

```rust
pub(crate) fn octavius_media_slot_metrics() -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_timeline_metrics`

Native definition

[media.rs:1523](../../apps/desktop/src-tauri/src/commands/media.rs#L1523)

```rust
pub(crate) fn octavius_timeline_metrics() -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_record_timeline_metric`

Native definition

[media.rs:1530–1534](../../apps/desktop/src-tauri/src/commands/media.rs#L1530-L1534)

```rust
pub(crate) fn octavius_record_timeline_metric(
    stage: String,
    elapsed_ms: f64,
    clip_id: Option<String>,
) {
```

Representative UI literal reference

[upload-store.ts:73–78](../../apps/editor-ui/src/store/upload-store.ts#L73-L78)

```typescript
  console.log(`[timeline-readiness] ${stage}`, { id: id ?? null, elapsedMs: rounded });
  if (isNativeShell()) {
    invokeNative("octavius_record_timeline_metric", {
      stage,
      elapsedMs: rounded,
      clipId: id ?? null,
```

Other UI files and first literal locations

[upload-store.ts:75](../../apps/editor-ui/src/store/upload-store.ts#L75)

### `octavius_media_slot_metrics_reset`

Native definition

[media.rs:1541](../../apps/desktop/src-tauri/src/commands/media.rs#L1541)

```rust
pub(crate) fn octavius_media_slot_metrics_reset() {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/playback

### `octavius_playback_play`

Native definition

[playback.rs:150](../../apps/desktop/src-tauri/src/commands/playback.rs#L150)

```rust
pub(crate) fn octavius_playback_play(state: State<'_, AppState>) -> Result<PlaybackTransport, String> {
```

Representative UI literal reference

[native-transport-driver.ts:177–182](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L177-L182)

```typescript

	return {
		play: () => settle(timed("octavius_playback_play", invoke<NativePlaybackTransport>("octavius_playback_play"))),

		pause: () => settle(timed("octavius_playback_pause", invoke<NativePlaybackTransport>("octavius_playback_pause"))),

```

Other UI files and first literal locations

[use-export-workspace.ts:343](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L343), [native-transport-driver.ts:179](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L179)

### `octavius_playback_pause`

Native definition

[playback.rs:181](../../apps/desktop/src-tauri/src/commands/playback.rs#L181)

```rust
pub(crate) fn octavius_playback_pause(state: State<'_, AppState>) -> PlaybackTransport {
```

Representative UI literal reference

[native-transport-driver.ts:179–184](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L179-L184)

```typescript
		play: () => settle(timed("octavius_playback_play", invoke<NativePlaybackTransport>("octavius_playback_play"))),

		pause: () => settle(timed("octavius_playback_pause", invoke<NativePlaybackTransport>("octavius_playback_pause"))),

		toggle: (currentlyPlaying: boolean) =>
			settle(
```

Other UI files and first literal locations

[use-export-workspace.ts:343](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L343), [native-transport-driver.ts:181](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L181)

### `octavius_playback_stop`

Native definition

[playback.rs:194](../../apps/desktop/src-tauri/src/commands/playback.rs#L194)

```rust
pub(crate) fn octavius_playback_stop(state: State<'_, AppState>) -> PlaybackTransport {
```

Representative UI literal reference

[native-transport-driver.ts:221–226](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L221-L226)

```typescript
		},

		stop: () => settle(timed("octavius_playback_stop", invoke<NativePlaybackTransport>("octavius_playback_stop"))),

		// `rate: f64` needs no renaming (single word).
		setRate: (rate: number) =>
```

Other UI files and first literal locations

[native-transport-driver.ts:223](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L223)

### `octavius_playback_seek`

Native definition

[playback.rs:205–209](../../apps/desktop/src-tauri/src/commands/playback.rs#L205-L209)

```rust
pub(crate) fn octavius_playback_seek(
    state: State<'_, AppState>,
    time_ms: f64,
    origin: Option<String>,
) -> PlaybackTransport {
```

Representative UI literal reference

[use-export-workspace.ts:331–336](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L331-L336)

```typescript
      const next = Math.min(total, Math.max(0, ms));
      setCurrentTimeMs(next);
      if (native) void invokeNative("octavius_playback_seek", { timeMs: next });
    },
    [native, source.durationMs],
  );
```

Other UI files and first literal locations

[use-export-workspace.ts:333](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L333), [native-transport-driver.ts:196](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L196)

### `octavius_playback_step_frame`

Native definition

[playback.rs:229](../../apps/desktop/src-tauri/src/commands/playback.rs#L229)

```rust
pub(crate) fn octavius_playback_step_frame(state: State<'_, AppState>, direction: i32) -> PlaybackTransport {
```

Representative UI literal reference

[native-transport-driver.ts:210–215](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L210-L215)

```typescript
			for (let i = 0; i < Math.abs(frames); i += 1) {
				const pending = timed(
					"octavius_playback_step_frame",
					invoke<NativePlaybackTransport>("octavius_playback_step_frame", {
						direction,
					}),
```

Other UI files and first literal locations

[native-transport-driver.ts:212](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L212)

### `octavius_playback_set_rate`

Native definition

[playback.rs:236](../../apps/desktop/src-tauri/src/commands/playback.rs#L236)

```rust
pub(crate) fn octavius_playback_set_rate(state: State<'_, AppState>, rate: f64) -> PlaybackTransport {
```

Representative UI literal reference

[native-transport-driver.ts:225–230](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L225-L230)

```typescript
		// `rate: f64` needs no renaming (single word).
		setRate: (rate: number) =>
			settle(timed("octavius_playback_set_rate", invoke<NativePlaybackTransport>("octavius_playback_set_rate", { rate }))),

		// `in_ms`/`out_ms` on the Rust side; Tauri expects camelCase from JS.
		setLoop: (enabled: boolean, inMs: number, outMs: number) =>
```

Other UI files and first literal locations

[native-transport-driver.ts:227](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L227)

### `octavius_playback_set_loop`

Native definition

[playback.rs:244–249](../../apps/desktop/src-tauri/src/commands/playback.rs#L244-L249)

```rust
pub(crate) fn octavius_playback_set_loop(
    state: State<'_, AppState>,
    enabled: bool,
    in_ms: f64,
    out_ms: f64,
) -> PlaybackTransport {
```

Representative UI literal reference

[native-transport-driver.ts:231–236](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L231-L236)

```typescript
			settle(
				timed(
					"octavius_playback_set_loop",
					invoke<NativePlaybackTransport>("octavius_playback_set_loop", {
						enabled,
						inMs,
```

Other UI files and first literal locations

[native-transport-driver.ts:233](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L233)

### `octavius_playback_get_transport`

Native definition

[playback.rs:256](../../apps/desktop/src-tauri/src/commands/playback.rs#L256)

```rust
pub(crate) fn octavius_playback_get_transport(state: State<'_, AppState>) -> PlaybackTransport {
```

Representative UI literal reference

[native-transport-driver.ts:241–246](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L241-L246)

```typescript

		getTransport: () =>
			settle(timed("octavius_playback_get_transport", invoke<NativePlaybackTransport>("octavius_playback_get_transport"))),

		// `playhead_ms` on the Rust side; `playing`/`rate` need no renaming.
		syncFromStore: (playheadMs: number, playing: boolean, rate: number) =>
```

Other UI files and first literal locations

[native-transport-driver.ts:243](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L243)

### `octavius_playback_tick`

Native definition

[playback.rs:270](../../apps/desktop/src-tauri/src/commands/playback.rs#L270)

```rust
pub(crate) fn octavius_playback_tick(state: State<'_, AppState>, dt_ms: f64) -> PlaybackTransport {
```

Representative UI literal reference

[mds-client.ts:578–583](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L578-L583)

```typescript

const IPC_TRACE_EXCLUDE = new Set([
	"octavius_playback_tick",
	"octavius_preview_ack",
	"octavius_preview_fetched",
	"octavius_preview_diag",
```

Other UI files and first literal locations

[mds-client.ts:580](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L580)

### `octavius_playback_sync_from_store`

Native definition

[playback.rs:283–288](../../apps/desktop/src-tauri/src/commands/playback.rs#L283-L288)

```rust
pub(crate) fn octavius_playback_sync_from_store(
    state: State<'_, AppState>,
    playhead_ms: f64,
    playing: bool,
    rate: f64,
) -> PlaybackTransport {
```

Representative UI literal reference

[native-transport-driver.ts:247–252](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L247-L252)

```typescript
			settle(
				timed(
					"octavius_playback_sync_from_store",
					invoke<NativePlaybackTransport>("octavius_playback_sync_from_store", {
						playheadMs,
						playing,
```

Other UI files and first literal locations

[native-transport-driver.ts:249](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L249)

## commands/preview

### `octavius_preview_diagnostics`

Native definition

[preview.rs:42](../../apps/desktop/src-tauri/src/commands/preview.rs#L42)

```rust
pub(crate) fn octavius_preview_diagnostics(state: State<'_, AppState>) -> PreviewDiagnosticsView {
```

Representative UI literal reference

[native-readback-client.ts:174–179](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L174-L179)

```typescript
			settle(invoke<NativePreviewReadback>("octavius_preview_readback")),
		readPreviewDiagnostics: () =>
			settle(invoke<NativePreviewDiagnostics>("octavius_preview_diagnostics")),
		readAudioDiagnostics: () =>
			settle(invoke<AudioSourceReport[]>("octavius_audio_diagnose")),
		setDecodeDiagnosis: (enabled: boolean) =>
```

Other UI files and first literal locations

[native-readback-client.ts:176](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L176)

### `octavius_evaluate_scene`

Native definition

[preview.rs:246](../../apps/desktop/src-tauri/src/commands/preview.rs#L246)

```rust
pub(crate) fn octavius_evaluate_scene(state: State<'_, AppState>, time_ms: f64) -> EvaluatedSceneView {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_evaluate_scene_at_playhead`

Native definition

[preview.rs:256](../../apps/desktop/src-tauri/src/commands/preview.rs#L256)

```rust
pub(crate) fn octavius_evaluate_scene_at_playhead(state: State<'_, AppState>) -> EvaluatedSceneView {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_render_frame`

Native definition

[preview.rs:545–556](../../apps/desktop/src-tauri/src/commands/preview.rs#L545-L556)

```rust
pub(crate) async fn octavius_render_frame(
    app: tauri::AppHandle,
    time_ms: f64,
    width: u32,
    height: u32,
    req_id: Option<u64>,
    reason: Option<String>,
    // v13 Phase 2 explicit still quality: `"inspect"` selects the full-canvas
    // InspectRaster policy; absent/any other value keeps Delivered. This is
    // deliberately NOT overloaded onto `reason` (drag/seek/manual, etc.).
    still_quality: Option<String>,
) -> Result<RenderedFrameView, String> {
```

Representative UI literal reference

[export-client.ts:204–209](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L204-L209)

```typescript
  return settle(
    invoke<{ png_base64?: string; pngBase64?: string; width?: number; height?: number }>(
      "octavius_render_frame",
      { timeMs, width, height, reason: "export-workspace-preview" },
    ),
  ).then((frame) => {
```

Other UI files and first literal locations

[export-client.ts:206](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L206), [native-preview-driver.ts:199](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L199)

### `octavius_preview_readback`

Native definition

[preview.rs:677](../../apps/desktop/src-tauri/src/commands/preview.rs#L677)

```rust
pub(crate) fn octavius_preview_readback(state: State<'_, AppState>) -> Result<PreviewReadbackView, String> {
```

Representative UI literal reference

[native-readback-client.ts:172–177](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L172-L177)

```typescript
	return {
		readPreviewFrame: () =>
			settle(invoke<NativePreviewReadback>("octavius_preview_readback")),
		readPreviewDiagnostics: () =>
			settle(invoke<NativePreviewDiagnostics>("octavius_preview_diagnostics")),
		readAudioDiagnostics: () =>
```

Other UI files and first literal locations

[native-readback-client.ts:174](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L174)

### `octavius_preview_config`

Native definition

[preview.rs:694–700](../../apps/desktop/src-tauri/src/commands/preview.rs#L694-L700)

```rust
pub(crate) fn octavius_preview_config(
    state: State<'_, AppState>,
    enabled: bool,
    width: u32,
    height: u32,
    rendering_profile: Option<String>,
) -> Result<PreviewConfig, String> {
```

Representative UI literal reference

[native-preview-driver.ts:163–168](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L163-L168)

```typescript
			}
			return settle(
				invoke<NativePreviewConfig>("octavius_preview_config", {
					enabled,
					width,
					height,
```

Other UI files and first literal locations

[native-preview-driver.ts:165](../../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L165)

### `octavius_preview_get_config`

Native definition

[preview.rs:716](../../apps/desktop/src-tauri/src/commands/preview.rs#L716)

```rust
pub(crate) fn octavius_preview_get_config(state: State<'_, AppState>) -> PreviewConfig {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_preview_perf_snapshot`

Native definition

[preview.rs:743–745](../../apps/desktop/src-tauri/src/commands/preview.rs#L743-L745)

```rust
pub(crate) async fn octavius_preview_perf_snapshot(
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[preview-perf-transport.ts:395–400](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L395-L400)

```typescript
		snapshot: () =>
			required(
				() => invoke<PerfReport>("octavius_preview_perf_snapshot"),
				"octavius_preview_perf_snapshot",
			),

```

Other UI files and first literal locations

[preview-perf-transport.ts:397](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L397)

### `octavius_preview_perf_export`

Native definition

[preview.rs:764–767](../../apps/desktop/src-tauri/src/commands/preview.rs#L764-L767)

```rust
pub(crate) async fn octavius_preview_perf_export(
    app: tauri::AppHandle,
    file_name: Option<String>,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[preview-perf-transport.ts:405–410](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L405-L410)

```typescript
				() =>
					invoke<{ path: string }>(
						"octavius_preview_perf_export",
						fileName === undefined ? undefined : { fileName },
					),
				"octavius_preview_perf_export",
```

Other UI files and first literal locations

[preview-perf-transport.ts:407](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L407)

### `octavius_preview_perf_reset`

Native definition

[preview.rs:793](../../apps/desktop/src-tauri/src/commands/preview.rs#L793)

```rust
pub(crate) async fn octavius_preview_perf_reset() -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[preview-perf-transport.ts:415–420](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L415-L420)

```typescript
				() =>
					invoke<{ ok: boolean; enabled?: boolean }>(
						"octavius_preview_perf_reset",
					),
				"octavius_preview_perf_reset",
			),
```

Other UI files and first literal locations

[preview-perf-transport.ts:417](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L417)

### `octavius_preview_diag`

Native definition

[preview.rs:868](../../apps/desktop/src-tauri/src/commands/preview.rs#L868)

```rust
pub(crate) fn octavius_preview_diag() -> serde_json::Value {
```

Representative UI literal reference

[native-readback-client.ts:182–187](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L182-L187)

```typescript
			),
		readPreviewDiag: () =>
			settle(invoke<PreviewDiagSnapshot>("octavius_preview_diag")),
	};
}

```

Other UI files and first literal locations

[mds-client.ts:583](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L583), [native-readback-client.ts:184](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L184), [stage5-telemetry.ts:157](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L157)

### `octavius_preview_decode_diagnosis`

Native definition

[preview.rs:945](../../apps/desktop/src-tauri/src/commands/preview.rs#L945)

```rust
pub(crate) fn octavius_preview_decode_diagnosis(enabled: bool) {
```

Representative UI literal reference

[native-readback-client.ts:178–183](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L178-L183)

```typescript
			settle(invoke<AudioSourceReport[]>("octavius_audio_diagnose")),
		setDecodeDiagnosis: (enabled: boolean) =>
			settle(invoke<void>("octavius_preview_decode_diagnosis", { enabled })).then(
				() => undefined,
			),
		readPreviewDiag: () =>
```

Other UI files and first literal locations

[native-readback-client.ts:180](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L180)

## commands/preview_stream

### `octavius_preview_attach_stream`

Native definition

[preview_stream.rs:29–33](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L29-L33)

```rust
pub async fn octavius_preview_attach_stream(
    app: AppHandle,
    webview: Webview,
    channel: tauri::ipc::JavaScriptChannelId,
) -> Result<PreviewStreamBinding, String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:553–558](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L553-L558)

```tsx
							})
						: internals.invoke<PreviewStreamBinding>(
								"octavius_preview_attach_stream",
								{ channel: `__CHANNEL__:${callbackId}` },
							));
					// A newer init (StrictMode remount / retry) may have started
```

Other UI files and first literal locations

[webgpu-preview-canvas.tsx:555](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L555)

### `octavius_preview_detach_stream`

Native definition

[preview_stream.rs:100–103](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L100-L103)

```rust
pub fn octavius_preview_detach_stream(
    app: AppHandle,
    context_id: Option<u64>,
) -> Result<(), String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:349–354](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L349-L354)

```tsx
						});
					} else {
						void internals.invoke("octavius_preview_detach_stream", {
							contextId: boundContextId.current ?? undefined,
						});
					}
```

Other UI files and first literal locations

[webgpu-preview-canvas.tsx:351](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L351)

### `octavius_preview_stream_status`

Native definition

[preview_stream.rs:122](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L122)

```rust
pub fn octavius_preview_stream_status(app: AppHandle) -> Result<bool, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_preview_ack`

Native definition

[preview_stream.rs:147–151](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L147-L151)

```rust
pub fn octavius_preview_ack(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:438–443](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L438-L443)

```tsx
										| "obsolete"
										| "failed";
								}>(internals, "octavius_preview_ack", {
									contextId: frame.identity.context_id,
									sequence: frame.identity.sequence,
								})
```

Other UI files and first literal locations

[mds-client.ts:581](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L581), [webgpu-preview-canvas.tsx:440](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L440)

### `octavius_preview_fetched`

Native definition

[preview_stream.rs:132–136](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L132-L136)

```rust
pub fn octavius_preview_fetched(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<(), String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:515–520](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L515-L520)

```tsx
							});
					} else {
						void acknowledgeFrame(internals, "octavius_preview_fetched", {
								contextId: frame.identity.context_id,
								sequence: frame.identity.sequence,
							})
```

Other UI files and first literal locations

[mds-client.ts:582](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L582), [webgpu-preview-canvas.tsx:517](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L517)

### `octavius_preview_presentation_status`

Native definition

[preview_stream.rs:218](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L218)

```rust
pub fn octavius_preview_presentation_status(app: AppHandle) -> Result<serde_json::Value, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/project

### `octavius_new_project`

Native definition

[project.rs:12–16](../../apps/desktop/src-tauri/src/commands/project.rs#L12-L16)

```rust
pub(crate) fn octavius_new_project(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-persistence-client.ts:215–220](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L215-L220)

```typescript
			fenceProjectSwitch();
			return ordering(() =>
				invoke<NativeProjectJson>("octavius_new_project", { name: name ?? null }),
			);
		},

```

Other UI files and first literal locations

[native-persistence-client.ts:217](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L217)

### `octavius_project_io_begin`

Native definition

[project.rs:58–61](../../apps/desktop/src-tauri/src/commands/project.rs#L58-L61)

```rust
pub(crate) fn octavius_project_io_begin(
    state: State<'_, AppState>,
    operation: String,
) -> Result<Option<ProjectIoBeginResponse>, String> {
```

Representative UI literal reference

[native-persistence-client.ts:194–199](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L194-L199)

```typescript
	return {
		beginProjectIo: (kind: ProjectPickerKind) =>
			settle(invoke<ProjectIoBegin | null>("octavius_project_io_begin", { operation: kind })),

		saveProject: (token: string) =>
			ordering(() => invoke<NativeProjectIo>("octavius_project_save", { token })),
```

Other UI files and first literal locations

[native-persistence-client.ts:196](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L196)

### `octavius_project_save`

Native definition

[project.rs:137–140](../../apps/desktop/src-tauri/src/commands/project.rs#L137-L140)

```rust
pub(crate) async fn octavius_project_save(
    state: State<'_, AppState>,
    token: String,
) -> Result<ProjectIo, String> {
```

Representative UI literal reference

[native-persistence-client.ts:197–202](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L197-L202)

```typescript

		saveProject: (token: string) =>
			ordering(() => invoke<NativeProjectIo>("octavius_project_save", { token })),

		saveCopyProject: (token: string) =>
			ordering(() => invoke<NativeProjectIo>("octavius_project_save_copy", { token })),
```

Other UI files and first literal locations

[native-persistence-client.ts:199](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L199)

### `octavius_project_save_copy`

Native definition

[project.rs:153–156](../../apps/desktop/src-tauri/src/commands/project.rs#L153-L156)

```rust
pub(crate) async fn octavius_project_save_copy(
    state: State<'_, AppState>,
    token: String,
) -> Result<ProjectIo, String> {
```

Representative UI literal reference

[native-persistence-client.ts:200–205](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L200-L205)

```typescript

		saveCopyProject: (token: string) =>
			ordering(() => invoke<NativeProjectIo>("octavius_project_save_copy", { token })),

		saveCurrentProject: () =>
			ordering(() => invoke<NativeProjectIo | null>("octavius_project_save_current")),
```

Other UI files and first literal locations

[native-persistence-client.ts:202](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L202)

### `octavius_project_save_current`

Native definition

[project.rs:165–167](../../apps/desktop/src-tauri/src/commands/project.rs#L165-L167)

```rust
pub(crate) async fn octavius_project_save_current(
    state: State<'_, AppState>,
) -> Result<Option<ProjectIo>, String> {
```

Representative UI literal reference

[native-persistence-client.ts:203–208](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L203-L208)

```typescript

		saveCurrentProject: () =>
			ordering(() => invoke<NativeProjectIo | null>("octavius_project_save_current")),

		loadProject: (token: string) => {
			fenceProjectSwitch();
```

Other UI files and first literal locations

[native-persistence-client.ts:205](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L205)

### `octavius_project_load`

Native definition

[project.rs:259–263](../../apps/desktop/src-tauri/src/commands/project.rs#L259-L263)

```rust
pub(crate) fn octavius_project_load(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-persistence-client.ts:208–213](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L208-L213)

```typescript
			fenceProjectSwitch();
			return ordering(() =>
				invoke<unknown>("octavius_project_load", { token }),
			).then(unwrapLoadedProject);
		},

```

Other UI files and first literal locations

[native-persistence-client.ts:210](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L210)

### `octavius_project_hydrate`

Native definition

[project.rs:352–356](../../apps/desktop/src-tauri/src/commands/project.rs#L352-L356)

```rust
pub(crate) fn octavius_project_hydrate(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    project: serde_json::Value,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-persistence-client.ts:224–229](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L224-L229)

```typescript
			fenceProjectSwitch();
			return ordering(() =>
				invoke<unknown>("octavius_project_hydrate", { project }),
			).then(unwrapLoadedProject);
		},
	};
```

Other UI files and first literal locations

[native-persistence-client.ts:226](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L226)

### `octavius_get_project`

Native definition

[project.rs:521](../../apps/desktop/src-tauri/src/commands/project.rs#L521)

```rust
pub(crate) fn octavius_get_project(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-persistence-client.ts:219–224](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L219-L224)

```typescript
		},

		getProject: () => settle(invoke<NativeProjectJson>("octavius_get_project")),

		hydrateProject: (project: NativeProjectJson) => {
			fenceProjectSwitch();
```

Other UI files and first literal locations

[native-persistence-client.ts:221](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L221)

### `octavius_store_revision`

Native definition

[project.rs:532](../../apps/desktop/src-tauri/src/commands/project.rs#L532)

```rust
pub(crate) fn octavius_store_revision(state: State<'_, AppState>) -> u64 {
```

Representative UI literal reference

[native-history-client.ts:79–84](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L79-L84)

```typescript
		},

		storeRevision: () => settle(invoke<number>("octavius_store_revision")),
	};
}

```

Other UI files and first literal locations

[native-history-client.ts:81](../../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L81)

### `octavius_store_fence`

Native definition

[project.rs:538–540](../../apps/desktop/src-tauri/src/commands/project.rs#L538-L540)

```rust
pub(crate) fn octavius_store_fence(
    state: State<'_, AppState>,
) -> octavius_app::dispatch_fenced::RevisionFence {
```

Representative UI literal reference

[native-content-driver.ts:486–491](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L486-L491)

```typescript
		},
		getProjectFence: () => {
			const pending = invokeNative<RevisionFence>("octavius_store_fence");
			return pending ?? Promise.resolve(null);
		},
		getProjectEnvelope: () => {
```

Other UI files and first literal locations

[native-content-driver.ts:488](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L488)

## commands/scopes

### `octavius_compute_scopes`

Native definition

[scopes.rs:29–31](../../apps/desktop/src-tauri/src/commands/scopes.rs#L29-L31)

```rust
pub(crate) fn octavius_compute_scopes(
    state: State<'_, AppState>,
) -> Result<NativeScopeData, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/snap

### `octavius_snap_begin`

Native definition

[snap.rs:96–99](../../apps/desktop/src-tauri/src/commands/snap.rs#L96-L99)

```rust
pub(crate) fn octavius_snap_begin(
    clips: Vec<Clip>,
    playhead_ms: Option<f64>,
) -> Result<u64, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_snap_evaluate`

Native definition

[snap.rs:119–128](../../apps/desktop/src-tauri/src/commands/snap.rs#L119-L128)

```rust
pub(crate) fn octavius_snap_evaluate(
    session_id: u64,
    desired_ms: f64,
    clip_duration_ms: f64,
    pixels_per_ms: f64,
    exclude_clip_id: String,
    track_id: String,
    snap_enabled: Option<bool>,
    allow_overlap: Option<bool>,
) -> Result<SnapEvaluateOut, String> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_snap_end`

Native definition

[snap.rs:164](../../apps/desktop/src-tauri/src/commands/snap.rs#L164)

```rust
pub(crate) fn octavius_snap_end(session_id: u64) -> bool {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/source_monitor

### `octavius_source_open`

Native definition

[source_monitor.rs:29–33](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L29-L33)

```rust
pub async fn octavius_source_open(
    app: AppHandle,
    asset_id: String,
    restore_position_ms: Option<f64>,
) -> Result<SourceOpenResult, String> {
```

Representative UI literal reference

[source-monitor-store.ts:171–176](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L171-L176)

```typescript
			stopPolling();
			try {
				const res = await invoke<SourceOpenResultDto>("octavius_source_open", {
					assetId,
					restorePositionMs: previous?.positionMs ?? reviewed?.lastPositionMs ?? null,
				});
```

Other UI files and first literal locations

[source-monitor-store.ts:173](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L173)

### `octavius_source_close`

Native definition

[source_monitor.rs:272](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L272)

```rust
pub fn octavius_source_close(app: AppHandle, session_id: String) -> Result<(), String> {
```

Representative UI literal reference

[source-monitor-store.ts:222–227](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L222-L227)

```typescript
			}
			if (entry?.sessionId) {
				void invoke("octavius_source_close", {
					sessionId: entry.sessionId,
				}).catch(() => {});
			}
```

Other UI files and first literal locations

[source-monitor-store.ts:224](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L224)

### `octavius_source_play`

Native definition

[source_monitor.rs:288–292](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L288-L292)

```rust
pub fn octavius_source_play(
    app: AppHandle,
    session_id: String,
    rate: Option<f64>,
) -> Result<SourceClockSnapshot, String> {
```

Representative UI literal reference

[source-monitor-store.ts:258–263](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L258-L263)

```typescript
			const nextRate = rate ?? get().rate ?? 1;
			try {
				await invoke<SourceClockSnapshotDto>("octavius_source_play", {
					sessionId: entry.sessionId,
					rate: nextRate === 0 ? 1 : nextRate,
				});
```

Other UI files and first literal locations

[source-monitor-store.ts:260](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L260)

### `octavius_source_pause`

Native definition

[source_monitor.rs:335–338](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L335-L338)

```rust
pub fn octavius_source_pause(
    app: AppHandle,
    session_id: String,
) -> Result<SourceClockSnapshot, String> {
```

Representative UI literal reference

[source-monitor-store.ts:273–278](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L273-L278)

```typescript
			try {
				const snap = await invoke<SourceClockSnapshotDto>(
					"octavius_source_pause",
					{ sessionId: entry.sessionId },
				);
				set({ playing: false, rate: snap.rate });
```

Other UI files and first literal locations

[source-monitor-store.ts:275](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L275)

### `octavius_source_seek`

Native definition

[source_monitor.rs:356–360](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L356-L360)

```rust
pub async fn octavius_source_seek(
    app: AppHandle,
    session_id: String,
    position_ms: f64,
) -> Result<SourceClockSnapshot, String> {
```

Representative UI literal reference

[source-monitor-store.ts:300–305](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L300-L305)

```typescript
			try {
				const snap = await invoke<SourceClockSnapshotDto>(
					"octavius_source_seek",
					{ sessionId: entry.sessionId, positionMs: clamped },
				);
				patchActive({ positionMs: snap.positionMs });
```

Other UI files and first literal locations

[source-monitor-store.ts:302](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L302)

### `octavius_source_step_frame`

Native definition

[source_monitor.rs:385–389](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L385-L389)

```rust
pub async fn octavius_source_step_frame(
    app: AppHandle,
    session_id: String,
    frames: i64,
) -> Result<SourceClockSnapshot, String> {
```

Representative UI literal reference

[source-monitor-store.ts:314–319](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L314-L319)

```typescript
			try {
				const snap = await invoke<SourceClockSnapshotDto>(
					"octavius_source_step_frame",
					{ sessionId: entry.sessionId, frames },
				);
				set({ playing: false });
```

Other UI files and first literal locations

[source-monitor-store.ts:316](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L316)

## commands/source_stream

### `octavius_source_status`

Native definition

[source_stream.rs:15–18](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L15-L18)

```rust
pub fn octavius_source_status(
    app: AppHandle,
    session_id: Option<String>,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[source-monitor-store.ts:108–113](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L108-L113)

```typescript
			}
			void invoke<{ current: SourceClockSnapshotDto | null }>(
				"octavius_source_status",
				{ sessionId: entry.sessionId },
			)
				.then((status) => {
```

Other UI files and first literal locations

[source-monitor-store.ts:110](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L110)

### `octavius_source_attach_stream`

Native definition

[source_stream.rs:70–74](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L70-L74)

```rust
pub async fn octavius_source_attach_stream(
    app: AppHandle,
    webview: Webview,
    channel: tauri::ipc::JavaScriptChannelId,
) -> Result<PreviewStreamBinding, String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:549–554](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L549-L554)

```tsx
				try {
					const binding = await (bindingKey === "source"
						? internals.invoke<PreviewStreamBinding>("octavius_source_attach_stream", {
								channel: `__CHANNEL__:${callbackId}`,
							})
						: internals.invoke<PreviewStreamBinding>(
```

Other UI files and first literal locations

[webgpu-preview-canvas.tsx:551](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L551)

### `octavius_source_detach_stream`

Native definition

[source_stream.rs:103–106](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L103-L106)

```rust
pub fn octavius_source_detach_stream(
    app: AppHandle,
    context_id: Option<u64>,
) -> Result<(), String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:345–350](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L345-L350)

```tsx
				detachHandler.current = () => {
					if (bindingKey === "source") {
						void internals.invoke("octavius_source_detach_stream", {
							contextId: boundContextId.current ?? undefined,
						});
					} else {
```

Other UI files and first literal locations

[webgpu-preview-canvas.tsx:347](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L347)

### `octavius_source_ack`

Native definition

[source_stream.rs:130–134](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L130-L134)

```rust
pub fn octavius_source_ack(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:420–425](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L420-L425)

```tsx
							// call) into the trace sample when sampling.
							if (bindingKey === "source") {
							void acknowledgeFrame(internals, "octavius_source_ack", {
									contextId: frame.identity.context_id,
									sequence: frame.identity.sequence,
							}).catch((error) => {
```

Other UI files and first literal locations

[webgpu-preview-canvas.tsx:422](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L422)

### `octavius_source_fetched`

Native definition

[source_stream.rs:118–122](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L118-L122)

```rust
pub fn octavius_source_fetched(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<(), String> {
```

Representative UI literal reference

[webgpu-preview-canvas.tsx:507–512](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L507-L512)

```tsx
					// successful present stays the presentation verdict.
					if (bindingKey === "source") {
						void acknowledgeFrame(internals, "octavius_source_fetched", {
								contextId: frame.identity.context_id,
								sequence: frame.identity.sequence,
							})
```

Other UI files and first literal locations

[webgpu-preview-canvas.tsx:509](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L509)

## commands/system

### `octavius_ping`

Native definition

[system.rs:10](../../apps/desktop/src-tauri/src/commands/system.rs#L10)

```rust
pub(crate) fn octavius_ping() -> String {
```

Representative UI literal reference

[native-event-bridge.ts:123–128](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L123-L128)

```typescript
 */
export function reportBootReady(): void {
	invokeNative<string>("octavius_ping")?.then(
		(body) => {
			console.log(`[native] boot ping ok (${body})`);
		},
```

Other UI files and first literal locations

[native-event-bridge.ts:125](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L125)

### `octavius_clock_anchor`

Native definition

[system.rs:18](../../apps/desktop/src-tauri/src/commands/system.rs#L18)

```rust
pub(crate) fn octavius_clock_anchor() -> serde_json::Value {
```

Representative UI literal reference

[stage5-telemetry.ts:136–141](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L136-L141)

```typescript
	async captureClockAnchor(): Promise<ClockAnchorSample | null> {
		const anchor = await invokeNative<{ monotonic_ms: number; wall_clock_ms: number }>(
			"octavius_clock_anchor",
		);
		if (anchor === null) return null;
		const sample: ClockAnchorSample = {
```

Other UI files and first literal locations

[stage5-telemetry.ts:138](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L138)

### `octavius_versions`

Native definition

[system.rs:25](../../apps/desktop/src-tauri/src/commands/system.rs#L25)

```rust
pub(crate) fn octavius_versions() -> Versions {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_runtime_status`

Native definition

[system.rs:37](../../apps/desktop/src-tauri/src/commands/system.rs#L37)

```rust
pub(crate) fn octavius_runtime_status() -> RuntimeStatus {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_system_telemetry`

Native definition

[system.rs:57](../../apps/desktop/src-tauri/src/commands/system.rs#L57)

```rust
pub(crate) async fn octavius_system_telemetry() -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[preview-perf-transport.ts:422–427](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L422-L427)

```typescript
		telemetry: () =>
			required(
				() => invoke<SystemTelemetry>("octavius_system_telemetry"),
				"octavius_system_telemetry",
			),
	};
```

Other UI files and first literal locations

[preview-perf-transport.ts:424](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L424), [stage5-telemetry.ts:160](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L160)

### `octavius_resource_telemetry_start`

Native definition

[system.rs:64](../../apps/desktop/src-tauri/src/commands/system.rs#L64)

```rust
pub(crate) fn octavius_resource_telemetry_start() -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_resource_telemetry_stop`

Native definition

[system.rs:75](../../apps/desktop/src-tauri/src/commands/system.rs#L75)

```rust
pub(crate) fn octavius_resource_telemetry_stop() -> serde_json::Value {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_resource_telemetry_summary`

Native definition

[system.rs:82–84](../../apps/desktop/src-tauri/src/commands/system.rs#L82-L84)

```rust
pub(crate) fn octavius_resource_telemetry_summary(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[stage5-telemetry.ts:153–158](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L153-L158)

```typescript
		const [resource_summary, resource_export, preview_diag, perf_snapshot, audio_session_stats, system_telemetry] =
			await Promise.all([
				invokeNative<unknown>("octavius_resource_telemetry_summary"),
				invokeNative<unknown>("octavius_resource_telemetry_export"),
				invokeNative<unknown>("octavius_preview_diag"),
				invokeNative<unknown>("octavius_perf_snapshot"),
```

Other UI files and first literal locations

[mds-client.ts:587](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L587), [stage5-telemetry.ts:155](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L155)

### `octavius_resource_telemetry_export`

Native definition

[system.rs:104–108](../../apps/desktop/src-tauri/src/commands/system.rs#L104-L108)

```rust
pub(crate) fn octavius_resource_telemetry_export(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    file_name: Option<String>,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[stage5-telemetry.ts:154–159](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L154-L159)

```typescript
			await Promise.all([
				invokeNative<unknown>("octavius_resource_telemetry_summary"),
				invokeNative<unknown>("octavius_resource_telemetry_export"),
				invokeNative<unknown>("octavius_preview_diag"),
				invokeNative<unknown>("octavius_perf_snapshot"),
				invokeNative<unknown>("octavius_audio_session_stats"),
```

Other UI files and first literal locations

[stage5-telemetry.ts:156](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L156)

### `octavius_perf_snapshot`

Native definition

[system.rs:160](../../apps/desktop/src-tauri/src/commands/system.rs#L160)

```rust
pub(crate) fn octavius_perf_snapshot(state: State<'_, AppState>) -> std::collections::HashMap<String, u64> {
```

Representative UI literal reference

[stage5-telemetry.ts:156–161](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L156-L161)

```typescript
				invokeNative<unknown>("octavius_resource_telemetry_export"),
				invokeNative<unknown>("octavius_preview_diag"),
				invokeNative<unknown>("octavius_perf_snapshot"),
				invokeNative<unknown>("octavius_audio_session_stats"),
				invokeNative<unknown>("octavius_system_telemetry"),
			]);
```

Other UI files and first literal locations

[stage5-telemetry.ts:158](../../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L158)

### `octavius_clock_probe`

Native definition

[system.rs:155](../../apps/desktop/src-tauri/src/commands/system.rs#L155)

```rust
pub(crate) fn octavius_clock_probe() -> u64 {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## commands/track_forward

### `octavius_track_forward_selection`

Native definition

[track_forward.rs:21–26](../../apps/desktop/src-tauri/src/commands/track_forward.rs#L21-L26)

```rust
pub(crate) fn octavius_track_forward_selection(
    state: State<'_, AppState>,
    anchor_clip_id: Option<String>,
    origin_ms: Option<f64>,
    all_tracks: Option<bool>,
) -> Result<Vec<String>, String> {
```

Representative UI literal reference

[track-forward-selection.ts:30–35](../../apps/editor-ui/src/features/editor/engine/track-forward-selection.ts#L30-L35)

```typescript
	if (isNativeShell()) {
		try {
			const ids = await invokeNative<string[]>("octavius_track_forward_selection", {
				anchorClipId: args.anchorClipId,
				originMs: args.originTimeMs ?? 0,
				allTracks: args.allTracks ?? false,
```

Other UI files and first literal locations

[track-forward-selection.ts:32](../../apps/editor-ui/src/features/editor/engine/track-forward-selection.ts#L32)

## commands/vcs

### `octavius_vcs_current_state`

Native definition

[vcs.rs:132–134](../../apps/desktop/src-tauri/src/commands/vcs.rs#L132-L134)

```rust
pub(crate) fn octavius_vcs_current_state(
    state: State<'_, AppState>,
) -> Result<VcsStateReport, String> {
```

Representative UI literal reference

[native-vcs-client.ts:253–258](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L253-L258)

```typescript
export class NativeVcsClient {
  async getCurrentState(): Promise<VcsStateReport | null> {
    const res = invokeVcs<VcsStateReport>("octavius_vcs_current_state");
    return res ? await res : null;
  }

```

Other UI files and first literal locations

[native-vcs-client.ts:255](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L255)

### `octavius_vcs_save_version`

Native definition

[vcs.rs:169–175](../../apps/desktop/src-tauri/src/commands/vcs.rs#L169-L175)

```rust
pub(crate) fn octavius_vcs_save_version(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    message: Option<String>,
    description: Option<String>,
    thumbnail_base64: Option<String>,
) -> Result<SaveVersionResponse, String> {
```

Representative UI literal reference

[native-vcs-client.ts:262–267](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L262-L267)

```typescript
    thumbnailBase64?: string;
  }): Promise<SaveVersionResponse | null> {
    const res = invokeVcs<SaveVersionResponse>("octavius_vcs_save_version", {
      message: params.message ?? null,
      description: params.description ?? null,
      thumbnailBase64: params.thumbnailBase64 ?? null,
```

Other UI files and first literal locations

[native-vcs-client.ts:264](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L264)

### `octavius_vcs_get_graph`

Native definition

[vcs.rs:243–245](../../apps/desktop/src-tauri/src/commands/vcs.rs#L243-L245)

```rust
pub(crate) fn octavius_vcs_get_graph(
    state: State<'_, AppState>,
) -> Result<GraphView, String> {
```

Representative UI literal reference

[native-vcs-client.ts:273–278](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L273-L278)

```typescript

  async getGraph(): Promise<GraphView | null> {
    const res = invokeVcs<GraphView>("octavius_vcs_get_graph");
    return res ? await res : null;
  }

```

Other UI files and first literal locations

[native-vcs-client.ts:275](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L275)

### `octavius_vcs_list_versions`

Native definition

[vcs.rs:252–254](../../apps/desktop/src-tauri/src/commands/vcs.rs#L252-L254)

```rust
pub(crate) fn octavius_vcs_list_versions(
    state: State<'_, AppState>,
) -> Result<Vec<CommitSummary>, String> {
```

Representative UI literal reference

[native-vcs-client.ts:278–283](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L278-L283)

```typescript

  async listVersions(): Promise<CommitSummary[] | null> {
    const res = invokeVcs<CommitSummary[]>("octavius_vcs_list_versions");
    return res ? await res : null;
  }

```

Other UI files and first literal locations

[native-vcs-client.ts:280](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L280)

### `octavius_vcs_compare_versions`

Native definition

[vcs.rs:261–265](../../apps/desktop/src-tauri/src/commands/vcs.rs#L261-L265)

```rust
pub(crate) fn octavius_vcs_compare_versions(
    state: State<'_, AppState>,
    base_commit_id: Option<String>,
    target_commit_id: String,
) -> Result<SemanticDiffReport, String> {
```

Representative UI literal reference

[native-vcs-client.ts:286–291](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L286-L291)

```typescript
    targetCommitId: string
  ): Promise<SemanticDiffReport | null> {
    const res = invokeVcs<SemanticDiffReport>("octavius_vcs_compare_versions", {
      baseCommitId: baseCommitId ?? null,
      targetCommitId,
    });
```

Other UI files and first literal locations

[native-vcs-client.ts:288](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L288)

### `octavius_vcs_switch_branch`

Native definition

[vcs.rs:285–289](../../apps/desktop/src-tauri/src/commands/vcs.rs#L285-L289)

```rust
pub(crate) fn octavius_vcs_switch_branch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    target_branch_id: String,
) -> Result<Option<serde_json::Value>, String> {
```

Representative UI literal reference

[native-vcs-client.ts:294–299](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L294-L299)

```typescript

  async switchBranch(targetBranchId: string): Promise<Record<string, unknown> | null> {
    const res = invokeVcs<Record<string, unknown> | null>("octavius_vcs_switch_branch", {
      targetBranchId,
    });
    const result = res ? await res : null;
```

Other UI files and first literal locations

[native-vcs-client.ts:296](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L296)

### `octavius_vcs_create_branch`

Native definition

[vcs.rs:333–339](../../apps/desktop/src-tauri/src/commands/vcs.rs#L333-L339)

```rust
pub(crate) fn octavius_vcs_create_branch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: String,
    from_commit_id: Option<String>,
    color: Option<String>,
) -> Result<BranchRef, String> {
```

Representative UI literal reference

[native-vcs-client.ts:307–312](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L307-L312)

```typescript
    color?: string
  ): Promise<BranchRef | null> {
    const res = invokeVcs<BranchRef>("octavius_vcs_create_branch", {
      name,
      fromCommitId: fromCommitId ?? null,
      color: color ?? null,
```

Other UI files and first literal locations

[native-vcs-client.ts:309](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L309)

### `octavius_vcs_restore_version`

Native definition

[vcs.rs:350–355](../../apps/desktop/src-tauri/src/commands/vcs.rs#L350-L355)

```rust
pub(crate) fn octavius_vcs_restore_version(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    create_new_version: bool,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-vcs-client.ts:321–326](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L321-L326)

```typescript
    createNewVersion: boolean = true
  ): Promise<Record<string, unknown> | null> {
    const res = invokeVcs<Record<string, unknown>>("octavius_vcs_restore_version", {
      commitId,
      createNewVersion,
    });
```

Other UI files and first literal locations

[native-vcs-client.ts:323](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L323)

### `octavius_vcs_preview_version`

Native definition

[vcs.rs:372–375](../../apps/desktop/src-tauri/src/commands/vcs.rs#L372-L375)

```rust
pub(crate) fn octavius_vcs_preview_version(
    state: State<'_, AppState>,
    commit_id: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-vcs-client.ts:331–336](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L331-L336)

```typescript

  async previewVersion(commitId: string): Promise<Record<string, unknown> | null> {
    const res = invokeVcs<Record<string, unknown>>("octavius_vcs_preview_version", {
      commitId,
    });
    return res ? await res : null;
```

Other UI files and first literal locations

[native-vcs-client.ts:333](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L333)

### `octavius_vcs_historical_export`

Native definition

[vcs.rs:386–399](../../apps/desktop/src-tauri/src/commands/vcs.rs#L386-L399)

```rust
pub(crate) fn octavius_vcs_historical_export(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    output_path: String,
    asset_dir: String,
    fps: u32,
    width: u32,
    height: u32,
    container: Option<String>,
    codec: Option<String>,
    audio_codec: Option<String>,
    quality: Option<String>,
) -> Result<String, String> {
```

Representative UI literal reference

[native-vcs-client.ts:378–383](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L378-L383)

```typescript
    quality?: string;
  }): Promise<string | null> {
    const res = invokeVcs<string>("octavius_vcs_historical_export", {
      commitId: params.commitId,
      outputPath: params.outputPath,
      assetDir: params.assetDir ?? "",
```

Other UI files and first literal locations

[native-vcs-client.ts:380](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L380)

### `octavius_vcs_combine_branches`

Native definition

[vcs.rs:451–457](../../apps/desktop/src-tauri/src/commands/vcs.rs#L451-L457)

```rust
pub(crate) fn octavius_vcs_combine_branches(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    source_commit_id: String,
    resolutions: Option<ConflictResolutionMap>,
    expected_head_commit_id: String,
) -> Result<CombineResponse, VcsCommandError> {
```

Representative UI literal reference

[native-vcs-client.ts:405–410](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L405-L410)

```typescript
    expectedHeadCommitId: string
  ): Promise<CombineResponse | null> {
    const res = invokeVcs<CombineResponse>("octavius_vcs_combine_branches", {
      sourceCommitId,
      resolutions: resolutions ? { choices: resolutions } : null,
      expectedHeadCommitId,
```

Other UI files and first literal locations

[native-vcs-client.ts:407](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L407)

### `octavius_vcs_revert_commit`

Native definition

[vcs.rs:807–813](../../apps/desktop/src-tauri/src/commands/vcs.rs#L807-L813)

```rust
pub(crate) async fn octavius_vcs_revert_commit(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    resolutions: Option<ConflictResolutionMap>,
    expected_head_commit_id: Option<String>,
) -> Result<VcsDeltaResponse, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_cherry_pick`

Native definition

[vcs.rs:825–831](../../apps/desktop/src-tauri/src/commands/vcs.rs#L825-L831)

```rust
pub(crate) async fn octavius_vcs_cherry_pick(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    source_commit_id: String,
    resolutions: Option<ConflictResolutionMap>,
    expected_head_commit_id: Option<String>,
) -> Result<VcsDeltaResponse, VcsCommandError> {
```

Representative UI literal reference

[native-vcs-client.ts:420–425](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L420-L425)

```typescript
    expectedHeadCommitId?: string
  ): Promise<VcsDeltaResponse | null> {
    const res = invokeVcs<VcsDeltaResponse>("octavius_vcs_cherry_pick", {
      sourceCommitId,
      resolutions: resolutions ? { choices: resolutions } : null,
      expectedHeadCommitId: expectedHeadCommitId ?? null,
```

Other UI files and first literal locations

[native-vcs-client.ts:422](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L422)

### `octavius_vcs_list_milestones`

Native definition

[vcs.rs:843–845](../../apps/desktop/src-tauri/src/commands/vcs.rs#L843-L845)

```rust
pub(crate) async fn octavius_vcs_list_milestones(
    state: State<'_, AppState>,
) -> Result<Vec<MilestoneRef>, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_render_dependency_manifest`

Native definition

[vcs.rs:853–855](../../apps/desktop/src-tauri/src/commands/vcs.rs#L853-L855)

```rust
pub(crate) async fn octavius_vcs_render_dependency_manifest(
    state: State<'_, AppState>,
) -> Result<RenderManifest, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_verify_render_dependencies`

Native definition

[vcs.rs:873–876](../../apps/desktop/src-tauri/src/commands/vcs.rs#L873-L876)

```rust
pub(crate) async fn octavius_vcs_verify_render_dependencies(
    state: State<'_, AppState>,
    request: VerifyDependenciesRequest,
) -> Result<ManifestVerificationReport, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_create_milestone`

Native definition

[vcs.rs:499–507](../../apps/desktop/src-tauri/src/commands/vcs.rs#L499-L507)

```rust
pub(crate) fn octavius_vcs_create_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    name: String,
    description: Option<String>,
    color: Option<String>,
    is_protected: bool,
) -> Result<MilestoneRef, String> {
```

Representative UI literal reference

[native-vcs-client.ts:437–442](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L437-L442)

```typescript
    isProtected?: boolean;
  }): Promise<MilestoneRef | null> {
    const res = invokeVcs<MilestoneRef>("octavius_vcs_create_milestone", {
      commitId: params.commitId,
      name: params.name,
      description: params.description ?? null,
```

Other UI files and first literal locations

[native-vcs-client.ts:439](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L439)

### `octavius_vcs_delete_milestone`

Native definition

[vcs.rs:518–522](../../apps/desktop/src-tauri/src/commands/vcs.rs#L518-L522)

```rust
pub(crate) fn octavius_vcs_delete_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    milestone_id: String,
) -> Result<(), String> {
```

Representative UI literal reference

[native-vcs-client.ts:450–455](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L450-L455)

```typescript

  async deleteMilestone(milestoneId: string): Promise<boolean> {
    const res = invokeVcs<void>("octavius_vcs_delete_milestone", { milestoneId });
    if (!res) return false;
    await res;
    notifyVcsChanged();
```

Other UI files and first literal locations

[native-vcs-client.ts:452](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L452)

### `octavius_vcs_rollback_branch`

Native definition

[vcs.rs:533–538](../../apps/desktop/src-tauri/src/commands/vcs.rs#L533-L538)

```rust
pub(crate) fn octavius_vcs_rollback_branch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    branch_id: String,
    target_commit_id: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-vcs-client.ts:461–466](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L461-L466)

```typescript
    targetCommitId: string
  ): Promise<Record<string, unknown> | null> {
    const res = invokeVcs<Record<string, unknown>>("octavius_vcs_rollback_branch", {
      branchId,
      targetCommitId,
    });
```

Other UI files and first literal locations

[native-vcs-client.ts:463](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L463)

### `octavius_vcs_scan_recovery`

Native definition

[vcs.rs:555–557](../../apps/desktop/src-tauri/src/commands/vcs.rs#L555-L557)

```rust
pub(crate) fn octavius_vcs_scan_recovery(
    state: State<'_, AppState>,
) -> Result<Vec<RecoveryCandidate>, String> {
```

Representative UI literal reference

[native-vcs-client.ts:471–476](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L471-L476)

```typescript

  async scanRecovery(): Promise<RecoveryCandidate[]> {
    const res = invokeVcs<RecoveryCandidate[]>("octavius_vcs_scan_recovery");
    return res ? (await res) ?? [] : [];
  }

```

Other UI files and first literal locations

[native-vcs-client.ts:473](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L473)

### `octavius_vcs_recover_candidate`

Native definition

[vcs.rs:567–571](../../apps/desktop/src-tauri/src/commands/vcs.rs#L567-L571)

```rust
pub(crate) fn octavius_vcs_recover_candidate(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    candidate_path: String,
) -> Result<serde_json::Value, String> {
```

Representative UI literal reference

[native-vcs-client.ts:476–481](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L476-L481)

```typescript

  async recoverCandidate(candidatePath: string): Promise<Record<string, unknown> | null> {
    const res = invokeVcs<Record<string, unknown>>("octavius_vcs_recover_candidate", {
      candidatePath,
    });
    const result = res ? await res : null;
```

Other UI files and first literal locations

[native-vcs-client.ts:478](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L478)

### `octavius_vcs_discard_recovery_candidate`

Native definition

[vcs.rs:606–609](../../apps/desktop/src-tauri/src/commands/vcs.rs#L606-L609)

```rust
pub(crate) fn octavius_vcs_discard_recovery_candidate(
    state: State<'_, AppState>,
    candidate_path: String,
) -> Result<bool, String> {
```

Representative UI literal reference

[native-vcs-client.ts:485–490](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L485-L490)

```typescript

  async discardCandidate(candidatePath: string): Promise<boolean> {
    const res = invokeVcs<boolean>("octavius_vcs_discard_recovery_candidate", {
      candidatePath,
    });
    return res ? (await res) ?? false : false;
```

Other UI files and first literal locations

[native-vcs-client.ts:487](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L487)

### `octavius_vcs_trigger_recovery_snapshot`

Native definition

[vcs.rs:622–624](../../apps/desktop/src-tauri/src/commands/vcs.rs#L622-L624)

```rust
pub(crate) fn octavius_vcs_trigger_recovery_snapshot(
    state: State<'_, AppState>,
) -> Result<bool, String> {
```

Representative UI literal reference

[native-vcs-client.ts:494–499](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L494-L499)

```typescript
    try {
      const res = invokeVcs<boolean>(
        "octavius_vcs_trigger_recovery_snapshot",
        undefined,
        { timeoutMs: 15_000 }
      );
```

Other UI files and first literal locations

[native-vcs-client.ts:496](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L496)

### `octavius_vcs_history_page`

Native definition

[vcs.rs:905–910](../../apps/desktop/src-tauri/src/commands/vcs.rs#L905-L910)

```rust
pub(crate) async fn octavius_vcs_history_page(
    state: State<'_, AppState>,
    anchor: Option<String>,
    offset: usize,
    limit: usize,
) -> Result<Vec<DagIndexEntry>, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_update_milestone`

Native definition

[vcs.rs:919–926](../../apps/desktop/src-tauri/src/commands/vcs.rs#L919-L926)

```rust
pub(crate) async fn octavius_vcs_update_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    milestone_id: String,
    name: Option<String>,
    description: Option<String>,
    protected: Option<bool>,
) -> Result<MilestoneRef, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_unprotect_milestone`

Native definition

[vcs.rs:937–941](../../apps/desktop/src-tauri/src/commands/vcs.rs#L937-L941)

```rust
pub(crate) async fn octavius_vcs_unprotect_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    milestone_id: String,
) -> Result<MilestoneRef, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_verify_integrity`

Native definition

[vcs.rs:950–952](../../apps/desktop/src-tauri/src/commands/vcs.rs#L950-L952)

```rust
pub(crate) async fn octavius_vcs_verify_integrity(
    state: State<'_, AppState>,
) -> Result<IntegrityReport, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_garbage_collect`

Native definition

[vcs.rs:960–964](../../apps/desktop/src-tauri/src/commands/vcs.rs#L960-L964)

```rust
pub(crate) async fn octavius_vcs_garbage_collect(
    state: State<'_, AppState>,
    grace_period_secs: Option<u64>,
    dry_run: bool,
) -> Result<GcReport, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_list_blocking_transactions`

Native definition

[vcs.rs:972–974](../../apps/desktop/src-tauri/src/commands/vcs.rs#L972-L974)

```rust
pub(crate) async fn octavius_vcs_list_blocking_transactions(
    state: State<'_, AppState>,
) -> Result<Vec<BlockingTransactionSummary>, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_abandon_conflict`

Native definition

[vcs.rs:982–986](../../apps/desktop/src-tauri/src/commands/vcs.rs#L982-L986)

```rust
pub(crate) async fn octavius_vcs_abandon_conflict(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    txn_id: String,
) -> Result<bool, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

### `octavius_vcs_resolve_conflict`

Native definition

[vcs.rs:1004–1009](../../apps/desktop/src-tauri/src/commands/vcs.rs#L1004-L1009)

```rust
pub(crate) async fn octavius_vcs_resolve_conflict(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    txn_id: String,
    resolved_project: serde_json::Value,
) -> Result<serde_json::Value, VcsCommandError> {
```

No literal UI reference found. Indirect or dynamic callers may exist.

## preview_render/commands

### `octavius_preview_render_set_enabled`

Native definition

[commands.rs:24–27](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L24-L27)

```rust
pub async fn octavius_preview_render_set_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
```

Representative UI literal reference

[native-preview-render-client.ts:110–115](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L110-L115)

```typescript
		setEnabled: (enabled: boolean) =>
			settle(
				invoke<null>("octavius_preview_render_set_enabled", { enabled }),
			),
		generate: (fromMs?: number, toMs?: number, tier?: NativePreviewRenderTier) =>
			settle(
```

Other UI files and first literal locations

[native-preview-render-client.ts:112](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L112)

### `octavius_preview_render_generate`

Native definition

[commands.rs:42–47](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L42-L47)

```rust
pub async fn octavius_preview_render_generate(
    state: State<'_, AppState>,
    from_ms: Option<f64>,
    to_ms: Option<f64>,
    tier: Option<String>,
) -> Result<String, String> {
```

Representative UI literal reference

[native-preview-render-client.ts:114–119](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L114-L119)

```typescript
		generate: (fromMs?: number, toMs?: number, tier?: NativePreviewRenderTier) =>
			settle(
				invoke<string>("octavius_preview_render_generate", {
					fromMs,
					toMs,
					tier,
```

Other UI files and first literal locations

[native-preview-render-client.ts:116](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L116)

### `octavius_preview_render_cancel`

Native definition

[commands.rs:71–74](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L71-L74)

```rust
pub async fn octavius_preview_render_cancel(
    state: State<'_, AppState>,
    job_id: Option<String>,
) -> Result<(), String> {
```

Representative UI literal reference

[native-preview-render-client.ts:121–126](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L121-L126)

```typescript
			),
		cancel: (jobId?: string) =>
			settle(invoke<null>("octavius_preview_render_cancel", { jobId })),
		status: () =>
			settle(
				invoke<NativePreviewRenderStatus>("octavius_preview_render_status"),
```

Other UI files and first literal locations

[native-preview-render-client.ts:123](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L123)

### `octavius_preview_render_status`

Native definition

[commands.rs:83–85](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L83-L85)

```rust
pub async fn octavius_preview_render_status(
    state: State<'_, AppState>,
) -> Result<PreviewRenderStatusWire, String> {
```

Representative UI literal reference

[native-preview-render-client.ts:124–129](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L124-L129)

```typescript
		status: () =>
			settle(
				invoke<NativePreviewRenderStatus>("octavius_preview_render_status"),
			),
		clear: () => settle(invoke<null>("octavius_preview_render_clear")),
	};
```

Other UI files and first literal locations

[native-preview-render-client.ts:126](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L126)

### `octavius_preview_render_clear`

Native definition

[commands.rs:129–131](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L129-L131)

```rust
pub async fn octavius_preview_render_clear(
    state: State<'_, AppState>,
) -> Result<(), String> {
```

Representative UI literal reference

[native-preview-render-client.ts:126–131](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L126-L131)

```typescript
				invoke<NativePreviewRenderStatus>("octavius_preview_render_status"),
			),
		clear: () => settle(invoke<null>("octavius_preview_render_clear")),
	};
}

```

Other UI files and first literal locations

[native-preview-render-client.ts:128](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L128)

## preview_surface/commands

### `octavius_preview_surface_status`

Native definition

[commands.rs:8](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L8)

```rust
pub(crate) fn octavius_preview_surface_status(state: State<'_, AppState>) -> PreviewSurfaceStatus {
```

Representative UI literal reference

[native-preview-surface-host.ts:51–56](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L51-L56)

```typescript
		if (payload && typeof payload.optedIn === "boolean") publish(payload);
	});
	const pending = invokeNative<NativeSurfaceStatus>("octavius_preview_surface_status");
	if (pending) {
		void pending.then(
			(status) => {
```

Other UI files and first literal locations

[native-preview-surface-host.ts:53](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L53)

### `octavius_preview_surface_attach`

Native definition

[commands.rs:14–17](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L14-L17)

```rust
pub(crate) fn octavius_preview_surface_attach(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<PreviewSurfaceStatus, String> {
```

Representative UI literal reference

[native-preview-surface-host.ts:152–157](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L152-L157)

```typescript
		};

		const attached = invokeNative<unknown>("octavius_preview_surface_attach");
		if (attached) {
			void attached
				.then(() => {
```

Other UI files and first literal locations

[native-preview-surface-host.ts:154](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L154)

### `octavius_preview_surface_set_bounds`

Native definition

[commands.rs:23–30](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L23-L30)

```rust
pub(crate) fn octavius_preview_surface_set_bounds(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<PreviewSurfaceStatus, String> {
```

Representative UI literal reference

[native-preview-surface-host.ts:130–135](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L130-L135)

```typescript
			if (!force && key === lastRef.current) return;
			lastRef.current = key;
			const bounds = invokeNative<unknown>("octavius_preview_surface_set_bounds", {
				x: values[0],
				y: values[1],
				width: values[2],
```

Other UI files and first literal locations

[native-preview-surface-host.ts:132](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L132)

### `octavius_preview_surface_set_visible`

Native definition

[commands.rs:36–40](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L36-L40)

```rust
pub(crate) fn octavius_preview_surface_set_visible(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    visible: bool,
) -> Result<PreviewSurfaceStatus, String> {
```

Representative UI literal reference

[native-preview-surface-host.ts:161–166](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L161-L166)

```typescript
					// from the very first frame.
					const visible = invokeNative<unknown>(
						"octavius_preview_surface_set_visible",
						{ visible: presentingRef.current },
					);
					if (visible) {
```

Other UI files and first literal locations

[native-preview-surface-host.ts:163](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L163)

### `octavius_preview_surface_detach`

Native definition

[commands.rs:46–49](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L46-L49)

```rust
pub(crate) fn octavius_preview_surface_detach(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<PreviewSurfaceStatus, String> {
```

Representative UI literal reference

[native-preview-surface-host.ts:200–205](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L200-L205)

```typescript
			if (hidden) {
				void hidden.then(() => {
					void invokeNative<unknown>("octavius_preview_surface_detach");
				});
			} else {
				void invokeNative<unknown>("octavius_preview_surface_detach");
```

Other UI files and first literal locations

[native-preview-surface-host.ts:202](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L202)

### `octavius_preview_surface_geometry_proof`

Native definition

[commands.rs:55–62](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L55-L62)

```rust
pub(crate) fn octavius_preview_surface_geometry_proof(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<win32::GeometryProof, String> {
```

Representative UI literal reference

[native-preview-surface-host.ts:142–147](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L142-L147)

```typescript
					// Geometry proof is deliberately separate from placement: it
					// asks Windows where the child actually went.
					void invokeNative<unknown>("octavius_preview_surface_geometry_proof", {
						x: values[0],
						y: values[1],
						width: values[2],
```

Other UI files and first literal locations

[native-preview-surface-host.ts:144](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L144)

## src/historical_preview

### `octavius_vcs_preview_begin`

Native definition

[historical_preview.rs:205–209](../../apps/desktop/src-tauri/src/historical_preview.rs#L205-L209)

```rust
pub(crate) fn octavius_vcs_preview_begin(
    state: State<'_, AppState>,
    project: serde_json::Value,
    commit_id: String,
) -> Result<PreviewStreamBinding, String> {
```

Representative UI literal reference

[native-vcs-client.ts:341–346](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L341-L346)

```typescript
    commitId: string,
  ): Promise<HistoricalPreviewBinding | null> {
    const res = invokeVcs<HistoricalPreviewBinding>("octavius_vcs_preview_begin", {
      project,
      commitId,
    });
```

Other UI files and first literal locations

[native-vcs-client.ts:343](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L343)

### `octavius_vcs_preview_frame`

Native definition

[historical_preview.rs:214–219](../../apps/desktop/src-tauri/src/historical_preview.rs#L214-L219)

```rust
pub(crate) async fn octavius_vcs_preview_frame(
    app: tauri::AppHandle,
    time_ms: f64,
    width: u32,
    height: u32,
) -> Result<HistoricalPreviewFrameAck, String> {
```

Representative UI literal reference

[native-vcs-client.ts:353–358](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L353-L358)

```typescript
    height: number = 0,
  ): Promise<HistoricalPreviewFrameAck | null> {
    const res = invokeVcs<HistoricalPreviewFrameAck>("octavius_vcs_preview_frame", {
      timeMs,
      width,
      height,
```

Other UI files and first literal locations

[native-vcs-client.ts:355](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L355)

### `octavius_vcs_preview_end`

Native definition

[historical_preview.rs:229](../../apps/desktop/src-tauri/src/historical_preview.rs#L229)

```rust
pub(crate) fn octavius_vcs_preview_end(state: State<'_, AppState>) -> Result<(), String> {
```

Representative UI literal reference

[native-vcs-client.ts:362–367](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L362-L367)

```typescript

  async endHistoricalPreview(): Promise<boolean> {
    const res = invokeVcs<boolean>("octavius_vcs_preview_end", {});
    return (await res) === true;
  }

```

Other UI files and first literal locations

[native-vcs-client.ts:364](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L364)
