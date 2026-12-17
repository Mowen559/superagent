# Spec Delta

## Purpose

定义身体适配器、执行脑、认知脑、控制脊柱和反射弧之间的单一状态/授权路径、消息边界及故障降级规则。

## ADDED Requirements

### Requirement: One Spinal Authority for State and Side Effects
SuperAgent SHALL use the existing stable execution runtime as the only authority for Run state, action authorization and external side effects. This logical control spine MUST reuse `SessionLedger`, Task Runtime, domain capability guards and the Tool Execution Gateway; it MUST NOT create a second Session ledger or parallel authorization path. The execution brain may advance a Run, while the cognitive brain and body adapters only submit typed proposals, observations and receipts.

#### Scenario: Cognitive proposal is not an executed action
- **WHEN** the cognitive brain returns a PlanProposal or diagnostic action
- **THEN** the execution runtime MUST check its schema, Session/Run identity, base plan revision, evidence freshness, current authorization and budget before accepting it, and MUST route any side effect through the existing capability guard and Tool Execution Gateway

#### Scenario: State authority is unavailable
- **WHEN** the SessionLedger or required capability guard cannot confirm state or authorization
- **THEN** the control spine MUST stop dispatching new side effects and preserve the last durable receipt for recovery

### Requirement: Active Runtime Starts Exactly Two Brain Processes
An active SuperAgent runtime SHALL automatically start exactly two long-lived brain processes: one execution parent and one cognitive child. They SHALL form one application instance through versioned private IPC and shared Session/Run identifiers, but MUST NOT share mutable task state.

#### Scenario: Active runtime starts its cognitive partner
- **WHEN** an active SuperAgent runtime starts
- **THEN** the execution process MUST spawn one cognitive child before accepting cognition-dependent work and MUST complete a protocol/build fingerprint handshake; readiness MUST report both process roles and their pinned versions

#### Scenario: Child startup or handshake fails
- **WHEN** the cognitive child cannot start, reports an incompatible protocol/build fingerprint, or exits before readiness
- **THEN** the runtime MUST report CognitiveUnavailable, MUST NOT claim dual-brain readiness or silently route model calls through a provider in the execution process, and MUST allow only explicitly supported deterministic reflex operations

### Requirement: Brain Roles Have Separate Capabilities
The execution parent MUST own the control spine, SessionLedger, authorization, body adapters and all tool side effects. The cognitive child MUST own model providers and complex reasoning, and MUST NOT receive tool execution, workspace write, authorization write or SessionLedger write capability.

#### Scenario: Cognitive child cannot perform execution side effects
- **WHEN** the cognitive child proposes a tool action or a terminal result
- **THEN** it MUST return a typed proposal to the execution parent, and only the parent MAY authorize/execute the action, verify the result and write SessionLedger facts

### Requirement: GPU Policy Work Stays Inside the Cognitive Process
GPU policy induction/update and any optional GPU inference SHALL run under a bounded scheduler inside the cognitive process. The compact promoted policy package MUST also be executable by its fixed interpreter on ordinary CPU targets. The active runtime MUST NOT create a third long-lived brain or learner process.

#### Scenario: Runtime does not start a third brain process
- **WHEN** GPU training or local policy evaluation is requested
- **THEN** the cognitive process MUST schedule the work within its bounded runtime and the active runtime MUST retain exactly one execution process and one cognitive process

### Requirement: Brain IPC Is Bounded and Correlated
All inter-brain requests and responses SHALL use bounded, versioned IPC frames with request correlation, Session/Run/Task identity, deadline, cancellation identity and evidence fingerprint. Protocol stdout MUST be reserved for frames; diagnostics MUST use a separate channel. The execution parent MUST reject stale, oversized, malformed, expired, duplicate or version-mismatched messages.

#### Scenario: Out-of-order cognitive response arrives after cancellation
- **WHEN** the execution parent has cancelled or timed out a cognition request and later receives its response
- **THEN** the parent MUST discard it, record the stale response and MUST NOT accept a plan, dispatch an action or change Run state

### Requirement: Cognitive Restart Preserves Pinned Versions
Cognitive restart MUST use the same pinned executable/model/policy fingerprints. It MUST NOT fall back to an in-process provider, a different model or a CPU result represented as GPU work.

#### Scenario: Cognitive child restarts
- **WHEN** the cognitive child exits unexpectedly during a Session
- **THEN** the parent MAY make a bounded restart using the Session's exact pinned build/model/policy fingerprints; if those are unavailable or the handshake fails, the parent MUST pause cognition-dependent work without changing the Session binding

#### Scenario: Candidate version is promoted
- **WHEN** a candidate policy or cognitive package passes its governance gate
- **THEN** it MUST become active only after the paired execution/cognitive process group has drained or been safely stopped and restarted with matching fingerprints; the active pair MUST NOT hot-swap code, Provider or policy in place

### Requirement: Versioned Messages Between Brain and Body Roles
Observation、PlanProposal、ActionIntent、ReflexDecision、ActionReceipt 和 ExperienceEpisode SHALL 使用版本化结构消息。消息按用途携带来源、Session/Run/Task、事件序号、证据指纹、deadline 和幂等身份。Brain roles MUST NOT share mutable Session state；观察来源或新鲜度缺失时 MUST 标记 Unknown 或过期。

#### Scenario: Stale proposal cannot overwrite newer work
- **WHEN** a PlanProposal references a plan revision older than the current Run revision
- **THEN** the execution runtime MUST reject it or request a fresh proposal without replacing accepted requirements or validation receipts

#### Scenario: Sensor result lacks provenance
- **WHEN** an observation has no trustworthy source identity, timestamp or required freshness evidence
- **THEN** the execution runtime MUST mark the affected fact Unknown or stale and MUST NOT use it as proof that an action succeeded

### Requirement: Deterministic Safety Reflexes Run Without Model Availability
Hard safety reflexes for cancellation, revoked authorization, expired deadlines, duplicate side effects, stale workspace baselines and completion without verification MUST execute locally and deterministically without an LLM or GPU call. These invariants MUST NOT be learned, weakened, or overridden by a promoted task policy. Any reflex that proposes an external side effect MUST still pass the same capability guard, idempotency and ledger checks as an ordinary action.

#### Scenario: Safety reflex blocks a revoked action
- **WHEN** authorization is revoked before an ActionIntent is dispatched
- **THEN** the reflex path MUST deny dispatch and record the denial without consulting the cognitive brain

#### Scenario: Reflex cannot claim task completion
- **WHEN** a safety or operational reflex reaches a likely terminal condition without an independent verification receipt
- **THEN** the Run MUST remain incomplete until the normal completion gate receives that receipt

### Requirement: Model-Free Reflexes Respond to Registered Structured Events
Phase A SHALL map a finite, versioned registry of structured Observation events to fixed responses or allow-listed actions without inference models. Unknown or malformed events MUST return an explicit unsupported/paused result. Every side effect MUST use the normal authorization, idempotency and receipt path.

#### Scenario: Registered event receives a deterministic response
- **WHEN** a registered test/build or runtime event arrives with valid source and workspace fingerprints while LLM and local policy inference are disabled
- **THEN** the runtime MUST return the event's fixed response or permitted action and record the rule version, result and zero model requests

#### Scenario: Unregistered event is not guessed
- **WHEN** an event is outside the registry or lacks required provenance
- **THEN** the runtime MUST report Unknown/unsupported and pause without dispatching a guessed action

### Requirement: Phase A Starts with an Explicit Event Set
The initial Phase A registry MUST include test/build results, user cancellation, authorization revocation, deadline expiry, duplicate-action detection, stale workspace baseline, and missing verification receipt. Adding an event MUST require a reviewed registry version change.

#### Scenario: Initial registry is frozen
- **WHEN** a Phase A registry version is certified
- **THEN** it MUST contain every initial event type and response defined in the frozen event matrix

### Requirement: Brain Failure Has Bounded Degradation
认知脑、GPU 策略或身体适配器不可用时，执行运行时 MAY 继续已接受计划中仍通过当前证据与授权检查的有限动作；否则 MUST 暂停并保留 Session 绑定。系统 MUST NOT 隐式切换模型或版本、扩大授权或伪造感知。账本或权限门控不可用时 MUST 停止新的副作用。

#### Scenario: Cognitive brain times out during a Run
- **WHEN** the cognitive brain does not return a valid proposal before its deadline
- **THEN** the execution runtime MUST continue only a remaining safe action from the accepted plan or pause for user input, while recording the timeout and preserving the pinned versions

#### Scenario: GPU is unavailable
- **WHEN** GPU training or decision inference fails
- **THEN** the Session MUST report GPU collaboration as unavailable for that operation, continue only eligible deterministic or already accepted work, and MUST NOT silently use CPU as GPU evidence

### Requirement: LLM-Disconnected Response Has an Explicit Scope
When all LLM routes are disabled, SuperAgent SHALL report which certified task types can still use local policy and deterministic reflexes. A local policy MAY select actions only from its certified structured scope; unknown or open-ended requests MUST be explicitly declined or paused. If all inference models are disabled, only Phase A deterministic reflexes and explicit deterministic commands remain available.

#### Scenario: Known diagnostic task runs without an LLM
- **WHEN** a structured test/build failure matches a certified compact policy learned with GPU participation and all LLM routes are disabled
- **THEN** the cognitive process MUST execute the bounded policy package using an explicitly reported available runtime (CPU is supported), and the execution runtime MUST process its proposal through the normal authorization and receipt path, record that no LLM request occurred, and report the independently verified result or abstention

#### Scenario: Unknown task arrives with no LLM route
- **WHEN** a request is outside the certified local policy scope and all LLM routes are disabled
- **THEN** SuperAgent MUST report the capability limit and pause or ask for a supported structured input; it MUST NOT invent a plan or claim a completed action

#### Scenario: All model inference is disabled
- **WHEN** both LLM routes and local learned-policy inference are disabled
- **THEN** only registered deterministic reflexes and explicitly invoked deterministic operations MAY respond; unknown natural-language tasks MUST be paused or declined, and the runtime MUST NOT claim semantic task understanding
