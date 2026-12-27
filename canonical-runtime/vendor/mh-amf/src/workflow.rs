//! Calls canonical AMF `WorkflowPlanner`. A plan is not a grant and not a run.
//!
//! `execute_plan` does not call `workflow_runtime`, `workflow_dispatch`, or a
//! worker. Those paths stay closed in this checkpoint.

use amf_core::services::ServiceRegistry;
use amf_core::workflow::{WorkflowDefinition, WorkflowError, WorkflowPlan, WorkflowPlanner};

pub fn plan_workflow(
    definition: &WorkflowDefinition,
    registry: &ServiceRegistry,
) -> Result<WorkflowPlan, WorkflowError> {
    WorkflowPlanner::plan(definition, registry)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionRefusal {
    /// No workflow runtime, dispatch adapter, or destination executor is linked.
    Closed,
}

pub fn execute_plan(_plan: &WorkflowPlan) -> Result<(), ExecutionRefusal> {
    Err(ExecutionRefusal::Closed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use amf_contracts::Identifier;
    use amf_core::services::{ServiceKind, ServiceSpec};
    use amf_core::workflow::{ApprovalRequirement, StepEffect, WorkflowStep};

    fn id(value: &str) -> Identifier {
        Identifier::parse(value).unwrap()
    }

    fn registry() -> ServiceRegistry {
        let mut registry = ServiceRegistry::default();
        registry
            .register(ServiceSpec {
                service_id: id("desk"),
                kind: ServiceKind::Custom,
                tenant_id: id("tenant-a"),
                app_router_id: id("router-a"),
                operations: vec!["forecast".into(), "status".into(), "history".into()],
                write_operations: vec!["history".into()],
                max_payload_bytes: 4096,
                max_result_bytes: 4096,
            })
            .unwrap();
        registry
    }

    fn step(
        name: &str,
        depends_on: &[&str],
        effect: StepEffect,
        approval: ApprovalRequirement,
        operation: &str,
    ) -> WorkflowStep {
        WorkflowStep {
            step_id: id(name),
            service_id: id("desk"),
            operation: id(operation),
            depends_on: depends_on.iter().copied().map(id).collect(),
            effect,
            approval,
            max_attempts: 1,
            timeout_seconds: 30,
            max_input_bytes: 64,
            max_output_bytes: 64,
        }
    }

    fn definition(tenant: &str, steps: Vec<WorkflowStep>) -> WorkflowDefinition {
        WorkflowDefinition {
            tenant: id(tenant),
            app_router: id("router-a"),
            workflow_id: id("daily"),
            revision: 1,
            trigger_event: id("tick"),
            steps,
        }
    }

    #[test]
    fn planner_orders_reads_and_execution_stays_closed() {
        let plan = plan_workflow(
            &definition(
                "tenant-a",
                vec![
                    step(
                        "report",
                        &["prep"],
                        StepEffect::Read,
                        ApprovalRequirement::None,
                        "status",
                    ),
                    step(
                        "prep",
                        &[],
                        StepEffect::Read,
                        ApprovalRequirement::None,
                        "forecast",
                    ),
                ],
            ),
            &registry(),
        )
        .unwrap();
        assert_eq!(plan.topological_order, vec![id("prep"), id("report")]);
        assert!(plan.approval_required_steps.is_empty());
        assert_eq!(execute_plan(&plan), Err(ExecutionRefusal::Closed));
    }

    #[test]
    fn cycles_wrong_effects_and_foreign_tenants_are_rejected() {
        let cycle = plan_workflow(
            &definition(
                "tenant-a",
                vec![
                    step(
                        "left",
                        &["right"],
                        StepEffect::Read,
                        ApprovalRequirement::None,
                        "forecast",
                    ),
                    step(
                        "right",
                        &["left"],
                        StepEffect::Read,
                        ApprovalRequirement::None,
                        "status",
                    ),
                ],
            ),
            &registry(),
        );
        assert_eq!(cycle, Err(WorkflowError::CyclicDependency));

        let write = plan_workflow(
            &definition(
                "tenant-a",
                vec![step(
                    "save",
                    &[],
                    StepEffect::Write,
                    ApprovalRequirement::None,
                    "history",
                )],
            ),
            &registry(),
        );
        assert_eq!(write, Err(WorkflowError::MissingExactApproval));

        let foreign = plan_workflow(
            &definition(
                "tenant-b",
                vec![step(
                    "prep",
                    &[],
                    StepEffect::Read,
                    ApprovalRequirement::None,
                    "forecast",
                )],
            ),
            &registry(),
        );
        assert_eq!(foreign, Err(WorkflowError::UnknownService));
    }
}
