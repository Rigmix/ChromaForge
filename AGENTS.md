# AGENTS.md — ChromaForge

## 0. Purpose and authority

This document defines the permanent engineering, architectural, security, product and quality standards for every human or AI agent working on this repository.

Read this document before writing, modifying, reviewing or generating code.

Instruction precedence:

1. Explicit instructions from the project owner.

2. This document.

3. Approved Architecture Decision Records and relevant documentation under `docs/`.

4. Approved product requirements and roadmap.

Do not silently resolve contradictory requirements.

Escalate material conflicts to the project owner.

Repository-specific instructions must never override applicable security, privacy or legal obligations.

Historical implementation reports, test counts and coverage claims are not authoritative evidence of the current repository state.

**---**

## 1. Project overview

ChromaForge is an open-source, local-first desktop platform for unified RGB lighting, wallpaper synchronization, visual profiles and setup automation across hardware vendors.

### Proposed initial technology stack

- Desktop: Tauri 2, React, TypeScript and Vite.
- Native core: Rust; Tokio where asynchronous I/O is justified.
- Persistence: SQLite and versioned JSON profile interchange.
- Hardware: OpenRGB SDK protocol initially; native HID and vendor adapters where justified.
- Integrations: Wallpaper Engine official CLI and operating-system APIs.
- Windows first; portable domain and adapter contracts for future Linux support.

These are proposed defaults, not claims about existing implementation. Verify feasibility before adoption. Significant changes require an ADR, independent review and owner approval.

### Golden rule

**Hardware capabilities = facts. Profiles = desired state. Verified device feedback = observed state. User = final authority.**

---

## 2. Non-negotiable product requirements

### 2.1 Language and accessibility

Use English for code, documentation, commits and pull requests. English is the proposed initial UI language; design for localization, including PT-PT, without hard-coded strings. Do not claim translations are complete without validation.

### 2.2 User control and open-source scope

Core lighting, profiles and automation must work locally without mandatory accounts, subscriptions, telemetry or cloud services. Do not introduce paid feature gates. External integrations may require separately licensed software or hardware. Users must be able to disable automation, pause effects and manually override active profiles. Define deterministic precedence and conflict resolution.

### 2.3 Hardware safety and compatibility

Never claim universal device support. Identify exact vendor, model, revision and supported capabilities; distinguish detected, supported, partially supported and unknown devices. Do not assume AMD GPU model names identify RGB controllers. Never perform arbitrary SMBus/I²C writes, firmware flashing, undocumented register probing or destructive hardware operations. Experimental protocols require documented evidence, explicit owner approval, bounded operations and controlled hardware validation. No kernel drivers, privilege escalation or driver installation without approval. Avoid competing RGB writers; detect conflicts where feasible and report them. Respect device limits, brightness and supported update rates. Provide reduced-motion and flashing-effect controls.

### 2.4 Profiles and integrations

Profiles describe desired lighting, effects, device mappings and wallpaper references. Applying a profile must report per-target success, failure, unsupported or unknown state; do not imply cross-device atomicity. Wallpaper Engine integration uses supported interfaces and must degrade gracefully when absent. Never redistribute proprietary wallpapers or binaries without permission. Import/export must use validated, versioned data and must not execute arbitrary commands. Community sharing and advanced editors are roadmap candidates, not mandatory MVP features.

---

## 3. Architecture

### 3.1 Architectural principles

Use a pragmatic combination of:

- Clean Architecture.

- Hexagonal Architecture (Ports and Adapters).

- Domain-Driven Design.

- SOLID.

- GRASP.

- Separation of Concerns.

- Design by Contract.

Prefer a modular architecture with explicit boundaries.

Do not introduce unnecessary microservices, distributed systems or architectural abstractions.

### 3.2 Architectural layers

The architecture consists of:

****Presentation****

- Desktop screens and UI components.

- Screen state.

- Navigation.

- Input collection and output presentation.

****Application****

- Use cases.

- Application services.

- Workflow orchestration.

- Permission and device ownership coordination.

- Input and output ports.

****Domain****

- Entities.

- Value objects.

- Domain services.

- Business rules.

- Policies.

- Invariants.

- Domain errors.

****Infrastructure and adapters****

- Database access.

- Operating-system and hardware providers.

- Wallpaper and lighting providers.

- Storage.

- Network clients.

- Runtime-specific implementations.

- Framework integration.

Source code dependencies must point inward.

The domain must not depend on React, Tauri, SQLite drivers, vendor SDKs or OS APIs.

### 3.3 Composition roots

Composition roots construct dependencies and delegate execution.

Tauri commands and native entry points must remain thin.

Prefer approximately 15 lines where practical, without sacrificing readability or correctness.

Business logic must not be embedded directly in controllers, routes, screens or composition roots.

### 3.4 Ports and adapters

Define explicit interfaces for external capabilities.

Examples:

- DeviceDiscovery.
- DeviceAdapter.
- ProfileRepository.
- WallpaperProvider.
- ProcessMonitor.
- EffectRenderer.
- EventSource.
- Clock.

Infrastructure implementations satisfy these contracts.

Use cases depend only on the capabilities they require.

Avoid framework-specific types crossing domain boundaries.

### 3.5 Domain-Driven Design

Identify bounded contexts according to actual business capabilities.

Potential contexts include:

- Device Management.
- Profiles and Scenes.
- Effects Rendering.
- Automation.
- External Integrations.
- Settings and Privacy.

These are candidate boundaries, not a mandatory microservice decomposition.

Use:

- Entities for objects with meaningful identity.

- Value objects for validated concepts.

- Aggregates where transactional consistency requires them.

- Domain services for behaviour that does not naturally belong to an entity.

- Domain events where meaningful decoupling is required.

- Explicit invariants.

- Consistent ubiquitous language.

Do not introduce DDD abstractions without a concrete domain need.

### 3.6 Design by Contract

Define explicit contracts for public interfaces and use cases.

Specify relevant:

- Preconditions.

- Postconditions.

- Invariants.

- Error conditions.

- Idempotency guarantees.

- Authorization requirements.

- Transactional guarantees.

Validate untrusted inputs at system boundaries.

Enforce critical invariants within the domain and database. Use a modular monolith with explicit in-process events where useful. Keep high-frequency frame delivery separate from control events; use bounded channels and a single writer per device. Do not introduce dynamic plugins or a separate daemon until justified. Model capabilities, desired state and observed state separately.

**---**

## 4. SOLID principles

Apply SOLID in practice rather than merely referencing it in documentation.

### 4.1 Single Responsibility Principle

Each module should have one coherent responsibility and one primary reason to change.

Review files exceeding approximately 300 lines for possible decomposition.

Do not split cohesive modules solely to satisfy arbitrary line counts.

### 4.2 Open/Closed Principle

Prefer extension through stable contracts, strategies, registries and composition.

Avoid repeatedly modifying stable business logic to introduce new providers or behaviours.

Do not introduce speculative extension mechanisms without an actual requirement.

### 4.3 Liskov Substitution Principle

All implementations of an interface must preserve its behavioural contract.

This includes:

- Return semantics.

- Error semantics.

- Authorization guarantees.

- Transactional behaviour.

- Idempotency guarantees.

Use shared contract tests for interchangeable implementations.

### 4.4 Interface Segregation Principle

Consumers must not depend on capabilities they do not use.

Review broad device and integration interfaces and split them by capability where necessary.

Prefer narrow, cohesive interfaces.

### 4.5 Dependency Inversion Principle

High-level policies must not depend directly on low-level implementations.

Inject dependencies through constructors, parameters or explicit dependency objects.

Never instantiate infrastructure dependencies inside domain logic.

Avoid hidden dependencies and service locator patterns.

**---**

## 5. GRASP principles

Apply all nine GRASP principles pragmatically.

### 5.1 Information Expert

Assign responsibilities to the component possessing the information required to fulfil them.

### 5.2 Creator

Assign object creation to the component with the appropriate ownership, aggregation or initialization knowledge.

Use factories when construction requires meaningful coordination.

### 5.3 Controller

Controllers receive system events and delegate to application use cases.

Controllers must not become repositories of business logic.

### 5.4 Low Coupling

Minimize unnecessary dependencies between modules.

Avoid exposing implementation details across architectural boundaries.

### 5.5 High Cohesion

Group closely related responsibilities.

Avoid utility modules containing unrelated functionality.

### 5.6 Polymorphism

Use polymorphism when behaviour varies by type or implementation.

Avoid unnecessary type-based conditional chains.

### 5.7 Pure Fabrication

Introduce focused services when responsibilities do not naturally belong to domain entities and doing so improves cohesion.

### 5.8 Indirection

Use adapters, ports and mappers to decouple independently changing components.

### 5.9 Protected Variations

Identify volatile dependencies and protect stable application logic behind explicit contracts.

Examples include hardware protocols, vendor SDKs, wallpaper providers and rendering algorithms.

**---**

## 6. General engineering principles

Apply:

- DRY: Don't Repeat Yourself.

- KISS: Keep It Simple.

- YAGNI: You Aren't Gonna Need It.

- Separation of Concerns.

- Principle of Least Astonishment.

- Principle of Least Privilege.

- Composition over inheritance.

- Explicit over implicit behaviour.

- Fail-fast validation.

- Defensive programming at trust boundaries.

Avoid:

- Premature optimization.

- Premature abstraction.

- Speculative generalization.

- God objects.

- God services.

- Circular dependencies.

- Hidden mutable global state.

- Shotgun surgery.

- Feature envy.

- Primitive obsession where meaningful value objects are justified.

- Unnecessary design patterns.

- Distributed systems without a concrete operational need.

Prefer the simplest solution that satisfies the requirements and preserves correctness.

**---**

## 7. Design patterns

Use design patterns when they solve an identified problem.

Relevant patterns include:

- Strategy.

- Adapter.

- Factory Method.

- Abstract Factory.

- Repository.

- Specification.

- Decorator.

- Facade.

- Observer.

- Command.

- State.

- Chain of Responsibility.

- Template Method.

- Dependency Injection.

- Unit of Work.

- Transactional Outbox.

Do not implement every pattern merely because it appears in this document.

Do not introduce a pattern if straightforward code provides an equally maintainable solution.

CQRS, Event Sourcing, Saga and distributed coordination patterns require specific justification.

**---**

## 8. Database engineering and ACID

### 8.1 Atomicity

Operations modifying multiple related records must execute atomically when consistency requires it.

Use SQLite transactions.

Do not emulate atomicity through multiple independent writes followed by compensating deletes.

### 8.2 Consistency

The database is the authoritative enforcement layer for persistent data integrity.

Use appropriate:

- Foreign keys.

- Unique constraints.

- Check constraints.

- Not-null constraints.

- Enumerations or constrained values.

- Referential integrity.

- Transactional business invariants.

Application validation complements database constraints but does not replace them.

### 8.3 Isolation

Select transaction isolation and concurrency mechanisms according to actual invariants.

Avoid unsafe read-modify-write operations.

Prefer:

- Atomic conditional updates.

- `INSERT ... ON CONFLICT`.

- SQLite write transactions and bounded busy handling.

- Optimistic concurrency control where appropriate.

- Appropriate SQLite transaction modes.

Handle serialization failures and deadlocks appropriately.

### 8.4 Durability

Committed data must survive failures according to documented persistence guarantees.

Do not acknowledge successful operations before required persistence has completed.

Design recovery procedures and backup requirements according to actual operational needs.

### 8.5 Idempotency

Operations that may be retried must be designed to avoid unintended duplicate effects.

Use idempotency keys, unique constraints or equivalent mechanisms where appropriate.

Profile application, device reconnects and asynchronous jobs must have explicit retry semantics.

### 8.6 Cross-system consistency

Database transactions do not automatically include hardware writes or Wallpaper Engine operations.

For cross-system operations, use appropriate mechanisms such as:

- Idempotent workflows.

- Durable job state.

- Transactional outbox.

- Explicit compensation.

- Reconciliation.

Do not claim distributed atomicity without evidence.

### 8.7 Database migrations

Migrations must be:

- Forward-only.

- Sequentially identifiable.

- Reproducible.

- Reviewed.

- Tested.

- Immutable after application to shared environments.

Correct applied migrations through new migrations.

Each relevant schema change must include appropriate:

- Constraints.


- Indexes.


- Migration tests.

- Compatibility considerations.

Never reset a production or shared database without explicit authorization.

### 8.8 SQLite and hardware consistency

Enable foreign keys on each connection. Evaluate WAL, busy timeouts and durability settings with evidence. Use parameterized SQL. Test migration and recovery on disposable copies. Persist desired state separately from observed state; external hardware writes cannot be rolled back by SQL. Reconcile partial failures and never blindly replay unsafe commands.

---

## 9. IPC and API engineering

Design explicit and stable API contracts.

Use:

- Consistent request and response schemas.

- Runtime input validation.

- Explicit error codes.

- Typed IPC errors and explicit result states.

- Consistent pagination.

- Request size limits.

- API versioning when required.

- Backward compatibility where appropriate.

- Idempotency for retryable mutations.

- Documented authorization requirements.

Never expose internal database models directly when doing so creates unnecessary coupling or security risks.

Use DTOs and mappers at architectural boundaries.

Maintain typed, versioned IPC contracts and profile schemas; use OpenAPI only if an HTTP API is introduced.

Validate API compatibility through contract tests.

**---**

## 10. Security engineering

Apply relevant OWASP Top 10, ASVS and API Security guidance proportionately; maintain a threat model for IPC, imported profiles, native adapters, plugins and updates. Do not claim certification without evidence.

### 10.1 Trust boundaries and privileges

Treat the WebView, imported files, external processes and device responses as untrusted. Validate every Tauri command in Rust. Use narrowly scoped Tauri capabilities, restrictive CSP, no remote content with privileged IPC, and no unrestricted shell or filesystem access. Run unprivileged by default; isolate any approved privileged helper and authenticate its local IPC. Do not expose OpenRGB SDK or local control endpoints to the network by default.

### 10.2 Input and execution safety

Validate schemas, lengths, numeric bounds, device identifiers, paths and external responses. Prevent path traversal, archive bombs, injection and resource exhaustion. Use explicit executable paths and argument arrays for Wallpaper Engine; never interpolate profile data into shell commands. Restrict integrations to documented operations. Do not load arbitrary native libraries or scripts from imported profiles.

### 10.3 Dependencies, secrets and updates

Prefer maintained dependencies; justify additions by security, license, maintenance, transitive dependencies, size and performance. Use lockfiles, dependency and secret scanning. Never commit credentials. Store optional secrets in OS credential storage. Verify release/update integrity and signatures; protect signing keys. Review licenses and redistribution obligations for OpenRGB, vendor SDKs and all assets. Do not assume protocol integration or linking automatically determines licensing.

### 10.4 Plugins

Start with compiled adapters. External plugins require an approved threat model, versioned contracts, explicit permissions, resource limits and isolation (such as a restricted process or WASM). Never execute untrusted plugins by default.

---

## 11. Privacy and GDPR

Apply privacy by design and default. Keep profiles and device metadata local. Screen capture, audio capture, process monitoring and diagnostics must be purpose-limited, transparent and controllable; do not transmit or persist raw capture data by default. Telemetry and crash uploads, if introduced, require explicit opt-in and documented retention. Redact usernames, paths, serial numbers, tokens and sensitive capture content from logs and exports.

Document each personal data category in `docs/privacy-audit.md`: DATA, PURPOSE, STORAGE, RETENTION, USER CONTROL, and where applicable legal basis, recipients, processors, transfers and deletion. Provide local export, correction and deletion mechanisms. Document caches, logs and backups; never claim complete erasure without evidence. If accounts or community services are later approved, implement applicable data subject rights, authorization and deletion workflows before release.

---

## 12. Artificial intelligence engineering (conditional)

AI is not required for the MVP. Prefer deterministic palette extraction and effects when sufficient. Any AI-assisted theme generation requires owner approval and a documented benefit. Keep provider interfaces independent, prompts versioned and outputs schema-validated. Treat prompts, imported content and model responses as untrusted; prevent prompt injection and direct privileged execution. AI suggestions must never directly issue hardware commands or override safety limits. Require user control, preserve uncertainty and abstain when appropriate. Evaluate quality, latency, cost, privacy, licensing and resource usage with reproducible evidence; distinguish mocks from real provider tests. Do not send screenshots or audio to external providers without explicit informed authorization.

---

## 13. Performance engineering

### 13.1 Evidence-driven optimization

Do not optimize solely based on theoretical language benchmarks.

Establish application-specific performance baselines.

Use profiling and reproducible benchmarks to identify actual bottlenecks.

Measure relevant:

- Median latency.

- P95 latency.

- P99 latency.

- Throughput.

- CPU consumption.

- Memory consumption.

- Desktop startup time.

- Application size.

- Frame rendering and device write latency.

- Database latency.

- Frame jitter and dropped frames.

- Idle CPU/GPU usage and power consumption where feasible.

Document the environment and methodology.

### 13.2 Database performance

Use appropriate indexes for actual query patterns.

Avoid N+1 queries.

Use pagination for potentially large result sets.

Prefer set-based SQL operations over unnecessary application-level loops.

Use query execution plans where appropriate.

### 13.3 Caching

Introduce caching only when justified.

Define:

- Cache keys.

- Ownership boundaries.

- Invalidation.

- Expiration.

- Consistency expectations.

- Privacy requirements.

Never allow cross-user data leakage through shared caches.

### 13.4 Technology optimization

Rust, Go, C#, Python and other technologies may be evaluated when they offer concrete advantages.

Consider Rust for:

- CPU-intensive image processing.

- Native inference.

- High-throughput native processing.

- Memory-sensitive workloads.

- Computationally intensive algorithms.

Consider Python for:

- Machine learning.

- Computer vision.

- Dataset processing.

- Model training and evaluation.

Consider alternative desktop frameworks or native libraries when justified. Measure idle and active CPU, memory, frame pacing and impact on game performance. Coalesce stale frames, cap update rates per device and avoid busy polling.

Do not introduce additional languages merely for technological diversity.

Significant technology migrations require an ADR, independent review and project owner approval.

**---**

## 14. Scalability and resilience

Use bounded queues, concurrency limits, timeouts, cancellation, safe retries with backoff and jitter, and backpressure where justified. Never retry indefinitely or replay unsafe hardware writes. Keep one authoritative writer per device. Handle hotplug, suspend/resume, adapter crashes and external application absence. Use monotonic time for animation and explicit lifecycle management. Drop stale frames rather than accumulating latency. Define job ownership, states, idempotency, cancellation and recovery for long-running work. Persist profiles safely and reconcile desired versus observed state after reconnect. Do not claim success when hardware feedback is unavailable. Avoid distributed infrastructure without a concrete need.

---

## 15. Desktop engineering

Keep React screens focused on presentation, state, navigation and interaction. Business rules belong in application/domain modules. Keep hardware I/O and rendering off the UI thread. Use typed IPC, bounded event subscriptions and cleanup on unmount. Define tray, window close, exit, startup and suspend/resume behavior; background execution and autostart must be user-controlled. Core functionality must work offline. Clearly identify stale or unavailable device state.

Follow applicable WCAG 2.2 AA principles: keyboard navigation, focus order, accessible labels, contrast, text scaling, reduced motion and non-colour-dependent status. Avoid excessive rendering, oversized assets and blocking operations. Test on actual Windows environments; do not claim Linux compatibility until verified.

---

## 16. Code quality

Use strong static typing where supported.

For TypeScript:

- Enable strict mode.

- Do not introduce unjustified `any`.

- Avoid `@ts-ignore`.

- Validate runtime data.

- Prefer discriminated unions for meaningful state modelling.

For Rust:

- Prefer safe Rust.

- Avoid `unsafe` unless explicitly justified and reviewed.

- Use explicit error handling.

- Avoid unnecessary panics in production paths.

- Run formatting, Clippy and relevant tests.

For other languages, apply equivalent idiomatic quality standards.

General requirements:

- Clear and meaningful names.

- Small, cohesive functions.

- Explicit errors.

- Minimal mutable state.

- No dead code.

- No unexplained magic numbers.

- No silently swallowed exceptions.

- No unnecessary duplication.

- No undocumented workarounds.

Comments should explain why, not repeat what the code does.

Separate behavioural changes from unrelated refactoring.

Mark temporary heuristics and incomplete implementations explicitly.

Do not leave critical TODOs disguised as completed functionality.

**---**

## 17. Testing strategy

### 17.1 Testing principles

Every significant behavioural change requires appropriate tests.

New domain logic must be tested before or alongside implementation.

Every corrected defect should receive a regression test where practical.

Prefer deterministic tests.

Mock external boundaries, not the domain logic under test.

### 17.2 Test categories

Use appropriate combinations of:

- Unit tests.

- Domain tests.

- Application use case tests.

- Integration tests.

- Database tests.

- Contract tests.

- End-to-end tests.

- Security tests.

- Authorization tests.

- Concurrency tests.

- Property-based tests.

- Performance tests.

- Accessibility tests.

- Regression tests.

Use mutation testing where it provides meaningful evidence of test quality.

Do not introduce expensive test infrastructure without justification.

### 17.3 Persistence and hardware tests

Test SQLite constraints, atomicity, concurrency, migration compatibility, profile schema validation and recovery. Use simulated devices and recorded protocol fixtures. Test disconnects, timeouts, partial application, unsupported capabilities, conflicting writers, suspend/resume and cancellation. Hardware compatibility requires real-device evidence identifying model, revision, OS and adapter version; mocks do not establish compatibility. Hardware tests must be opt-in and non-destructive.

### 17.4 Effects and integration tests

Use deterministic clocks and seeded inputs. Test frame pacing, color conversion, bounds, automation precedence and Wallpaper Engine command construction. Separate mocked integration tests from real application and hardware validation.

### 17.5 Baselines

Establish actual test counts from the current commit. Never weaken tests to obtain a passing result.

### 17.6 Validation commands

Verify actual repository scripts before running. Proposed commands include `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and frontend lint, typecheck, test and build scripts using the chosen lockfile. Validate Tauri packaging on Windows. Do not install tools without required approval.

### 17.7 Validation honesty

Never fabricate test results.

Use the following statuses:

- PASS.

- FAIL.

- NOT TESTED.

- BLOCKED.

- NOT APPLICABLE.

For tests that cannot be executed, document:

- The exact reason.

- Required environment.

- Exact reproduction commands.

- Expected validation scope.

Static inspection does not replace runtime validation.

**---**

## 18. Observability

Use structured and appropriately redacted logging.

Record relevant:

- Correlation identifiers.

- Operation identifiers.

- Error codes.

- Execution duration.

- Dependency failures.

- Device reconnects, dropped frames and adapter failures.

- Retry attempts.

- Relevant operational metrics.

Distinguish user-facing errors from internal diagnostics.

Use metrics and tracing where operationally justified.

Do not introduce expensive observability infrastructure without a demonstrated need.

**---**

## 19. Architecture Decision Records

Significant architectural decisions must be documented in ADRs.

Each ADR should contain:

- Context.

- Problem.

- Constraints.

- Alternatives.

- Decision.

- Rationale.

- Consequences.

- Security implications.

- Performance implications.

- Operational costs.

- Migration implications.

- Validation evidence.

- Status.

Use ADRs for significant changes involving:

- Programming languages.

- Frameworks.

- Infrastructure.

- Database architecture.

- IPC permissions and hardware access.

- Hardware protocols and plugin isolation.

- Data retention.

- Service boundaries.

- Security mechanisms.

Do not rewrite historical accepted decisions silently.

Supersede them with new ADRs when necessary.

**---**

## 20. CI/CD and quality gates

Maintain reproducible build and validation workflows.

Relevant quality gates include:

- Dependency installation.

- Formatting.

- Linting.

- Static analysis.

- Type checking.

- Unit tests.

- Integration tests.

- Database tests.

- Build validation.

- Dependency scanning.

- Secret scanning.

- Security regression tests.

Where practical, enforce critical architectural boundaries automatically.

A successful CI run does not establish production readiness by itself.

Do not bypass repository protection or required quality gates without explicit authorization.

Production deployments require appropriate approval.

**---**

## 21. Git and pull request workflow

### 21.1 Commits

Use small, focused commits.

Write clear English commit messages in the imperative mood.

Prefer Conventional Commits:

- `feat`

- `fix`

- `refactor`

- `test`

- `docs`

- `perf`

- `build`

- `ci`

- `chore`

Each commit should represent one coherent change.

Separate refactoring from unrelated behavioural changes.

Never commit secrets, generated dependency directories or unnecessary temporary files.

### 21.2 Branches and pull requests

Use meaningful branch names.

Pull requests should include:

- Purpose.

- Implementation summary.

- Requirements addressed.

- Architectural implications.

- Security implications.

- Actual validation results.

- Known limitations.

- Relevant ADRs.

- Relevant benchmark evidence.

Use draft pull requests when implementation or validation remains incomplete.

Do not claim that requirements are closed unless their acceptance criteria are satisfied.

### 21.3 Review

Significant changes require independent review.

Reviewers must inspect actual code, tests and relevant documentation.

Review findings should identify:

- Severity.

- Affected component.

- Concrete problem.

- Consequences.

- Recommended correction.

Resolve actionable findings before final approval.

Do not fabricate reviewer approvals.

When requesting human review, provide the exact pull request number and direct link.

### 21.4 Co-authorship

Use GitHub co-authorship trailers only when authorized and applicable to actual contributions. Verify associated email addresses; never invent them or rewrite history solely to add attribution. Workflow-specific co-authorship rules require explicit commissioning for this repository.

### 21.5 Repository safety

Do not:

- Force-push shared branches without authorization.

- Modify repository protection settings.

- Impersonate contributors.

- Discard another contributor's work.

- Merge pull requests without the required approval.

- Push directly to protected branches without authorization.

**---**

## 22. Documentation

Keep documentation synchronized with the implementation.

Update relevant documentation whenever changing:

- Product behaviour.

- Architecture.

- Public contracts.

- Security guarantees.

- Database schema.

- Data retention.

- Infrastructure.

- Configuration.

- Deployment.

- Operational procedures.

Maintain accurate:

- README files.

- Setup instructions.

- Environment examples.

- Architecture diagrams.

- ADRs.

- IPC, profile format and adapter documentation.

- Privacy documentation.

- Requirements and hardware compatibility matrix.

- Test evidence.

- Known limitations.

Documentation must distinguish implemented, verified and externally blocked functionality.

Do not claim 100% coverage or production readiness without sufficient evidence.

**---**

## 23. Agent implementation workflow

Before implementation:

1. Read this document.

2. Read relevant repository instructions.

3. Inspect the existing implementation.

4. Read relevant documentation and requirements.

5. Identify constraints and dependencies.

6. Establish the current validation baseline.

7. Define a concise implementation plan.

During implementation:

1. Work in small, testable vertical slices.

2. Preserve architectural boundaries.

3. Reuse valid existing implementations.

4. Avoid duplicate functionality.

5. Add or update appropriate tests.

6. Execute applicable validation.

7. Resolve identified defects.

8. Update documentation.

After implementation:

1. Inspect the complete diff.

2. Verify requirements coverage.

3. Run applicable quality gates.

4. Obtain required independent review.

5. Resolve actionable review findings.

6. Record actual validation evidence.

7. Prepare the appropriate commits and pull requests.

Use the `$implement` skill when available and required by the commissioning workflow.

Do not pretend that unavailable tools or skills were executed.

**---**

## 24. Parallel agents and workflow isolation

When multiple agents or projects are active:

- Establish explicit workstream ownership.

- Avoid concurrent conflicting edits.

- Use isolated branches or worktrees where appropriate.

- Coordinate shared contracts and dependencies.

- Avoid duplicate implementations.

- Preserve unrelated repositories.

- Preserve unrelated authentication settings.

- Avoid shared service conflicts.

- Respect available CPU, memory, disk space and model quotas.

Do not interrupt unrelated workflows.

Do not modify global development configuration without authorization.

Do not install system software, provision infrastructure or incur external costs without the required approval.

Do not expose credentials in agent messages, logs or reports.

**---**

## 25. Decision-making and escalation

Agents should autonomously resolve routine implementation decisions using:

- Existing requirements.

- Approved architecture.

- Established engineering practices.

- Repository conventions.

- Reproducible evidence.

- Independent review.

Escalate decisions involving:

- Ambiguous product requirements.

- Irreversible architectural changes.

- Significant technology migrations.

- New recurring costs.

- Production infrastructure.

- Destructive operations.

- Material security or privacy trade-offs.

- Missing permissions or credentials.

- Conflicting authoritative instructions.

If one workstream becomes blocked, continue independent actionable work.

Never fabricate missing requirements or approvals.

Respect explicit instructions to pause or perform an audit.

**---**

## 26. Definition of Done

A requirement is complete only when applicable conditions are satisfied:

- Acceptance criteria are met.

- Implementation is integrated.

- Architectural boundaries are respected.

- Security requirements are satisfied.

- Data integrity is preserved.

- Appropriate tests exist.

- Applicable tests pass.

- Regression risks have been assessed.

- Relevant documentation is updated.

- Required independent review is completed.

- Known limitations are disclosed.

- Changes are committed and submitted through the approved Git workflow.

Do not mark externally blocked or unverified functionality as fully complete.

**---**

## 27. Reporting format

Final implementation and audit reports should include:

### STATUS

PASS / FAIL / NOT TESTED / BLOCKED / NOT APPLICABLE by relevant area.

### IMPLEMENTATION

Actual changes and requirements addressed.

### VALIDATION

Commands executed and actual results.

### ARCHITECTURE

Significant decisions, alternatives and trade-offs.

### FINDINGS

- BLOCKER.

- HIGH.

- MEDIUM.

- LOW.

### MOCKS

External dependencies replaced by mocks and the resulting validation limitations.

### BLOCKERS

Remaining dependencies, missing permissions or required human intervention.

### GIT

Relevant commits, branches and pull request links.

### NEXT STEP

Concrete remaining actions.

Never present planned work as completed work.

Never fabricate evidence.

**---**

## 28. Repository state and technical debt

Inspect the actual repository before implementation. Do not assume the proposed stack, hardware support or integrations already exist. Maintain current status, compatibility evidence, technical debt and validation results in dedicated documents under `docs/`. Keep this permanent policy separate from temporary backlog items and historical test counts. Do not reimplement existing corrections.

---

## 29. Final engineering principle

Correctness before optimization.

Security before convenience.

Evidence before claims.

Simplicity before unnecessary complexity.

Maintainability before technological novelty.

User control before automation.

Hardware safety before compatibility claims.

****Hardware capabilities = facts. Profiles = desired state. Verified feedback = observed state. User = final authority.****