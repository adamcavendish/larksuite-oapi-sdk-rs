//! Transport policy shared by typed resources, raw requests and the Go bridge.
//! Reuse the bridge's method and route templates. Opt in by operation so an
//! unrelated endpoint in the same service keeps its own replay policy.

use crate::service::go_compatibility::GoCompatibilityEndpoint as Endpoint;

pub(super) fn template(path: &str, method: &http::Method) -> Option<&'static str> {
    // Gateway prefixes and individual IDs can both contain "open-apis".
    let path = path.trim_end_matches('/');
    path.match_indices("/open-apis").find_map(|(index, _)| {
        let route = path[index..].strip_prefix("/open-apis/")?;
        match_route(route, method)
    })
}

fn match_route(route: &str, method: &http::Method) -> Option<&'static str> {
    let (service, _) = route.split_once('/')?;
    let endpoints: &[Endpoint] = match service {
        "aily" => &[
            Endpoint::GetAilyV1AgentsByAgentIdArtifactsByAgentArtifactId,
            Endpoint::PostAilyV1AgentsByAgentIdAttachments,
            Endpoint::PostAilyV1AgentsByAgentIdChats,
            Endpoint::GetAilyV1AgentsByAgentIdChatsByAgentChatId,
            Endpoint::PostAilyV1AgentsByAgentIdSessions,
            Endpoint::DeleteAilyV1AgentsByAgentIdSessionsByAgentChatSessionId,
            Endpoint::GetAilyV1AgentsByAgentIdSessionsByAgentChatSessionId,
            Endpoint::GetAilyV1AgentsByAgentIdSessions,
            Endpoint::PostAilyV1AgentsByAgentIdAgentVisibilityCheck,
            Endpoint::GetAilyV1AppStats,
        ],
        "apaas" => &[Endpoint::PostApaasV1TenantAppMetricsQuery],
        "approval" => &[
            Endpoint::GetApprovalV4Districts,
            Endpoint::PostApprovalV4DistrictsSearch,
            Endpoint::PostApprovalV4InstancesAddCc,
            Endpoint::GetApprovalV4InstancesDetail,
            Endpoint::GetApprovalV4InstancesInitiated,
            Endpoint::PostApprovalV4InstancesRecall,
            Endpoint::PostApprovalV4InstancesRemind,
            Endpoint::PostApprovalV4InstancesSubscription,
            Endpoint::DeleteApprovalV4InstancesSubscription,
            Endpoint::PostApprovalV4TasksAddSign,
            Endpoint::PostApprovalV4TasksForward,
            Endpoint::GetApprovalV4Tasks,
            Endpoint::PostApprovalV4TasksPass,
            Endpoint::PostApprovalV4TasksRefuse,
            Endpoint::PostApprovalV4TasksRollback,
            Endpoint::PostApprovalV4TasksSubscription,
            Endpoint::DeleteApprovalV4TasksSubscription,
        ],
        "bitable" => &[
            Endpoint::GetBitableV1AppsByAppTokenBlockWorkflows,
            Endpoint::PostBitableV1AppsByAppTokenTablesByTableIdFieldGroups,
            Endpoint::PostBitableV1AppsByAppTokenTablesByTableIdFormsByFormIdUpgrade,
        ],
        "board" => &[Endpoint::DeleteBoardV1WhiteboardsByWhiteboardIdNodesBatchDelete],
        "contact" => &[Endpoint::PostContactV3UsersBasicBatch],
        "corehr" => &[
            Endpoint::PostCorehrV2CompaniesQueryMultiTimeline,
            Endpoint::PostCorehrV2CostCentersQueryMultiTimeline,
            Endpoint::PostCorehrV2CostCentersTree,
            Endpoint::PostCorehrV2CustomOrgCreateEmpCustomOrg,
            Endpoint::PostCorehrV2CustomOrgDel,
            Endpoint::PostCorehrV2CustomOrgEditEmpCustomOrg,
            Endpoint::GetCorehrV2CustomOrgEmploymentCustomOrgRecord,
            Endpoint::GetCorehrV2CustomOrgQuerybyid,
            Endpoint::PostCorehrV2LocationsQueryMultiTimeline,
            Endpoint::PostCorehrV2ProbationEdit,
            Endpoint::PostCorehrV2QueryFlowDataTemplate,
            Endpoint::PostCorehrV2ProcessStart,
        ],
        "drive" => &[
            Endpoint::PostDriveV1FilesByFileTokenCommentsByCommentIdReplies,
            Endpoint::DeleteDriveV1UserRemoveSubscription,
            Endpoint::PostDriveV1UserSubscription,
            Endpoint::GetDriveV1UserSubscriptionStatus,
            Endpoint::PostDriveV2FilesByFileTokenCommentsReaction,
        ],
        "event" => &[Endpoint::GetEventV1Connection],
        "mail" => &[
            Endpoint::PostMailV1MultiEntitySearch,
            Endpoint::GetMailV1UserMailboxesByUserMailboxIdAccessibleMailboxes,
            Endpoint::GetMailV1UserMailboxesByUserMailboxIdProfile,
            Endpoint::PostMailV1UserMailboxesByUserMailboxIdLabels,
            Endpoint::DeleteMailV1UserMailboxesByUserMailboxIdLabelsByLabelId,
            Endpoint::PatchMailV1UserMailboxesByUserMailboxIdLabelsByLabelId,
            Endpoint::GetMailV1UserMailboxesByUserMailboxIdThreadsByThreadIdMessages,
            Endpoint::GetMailV1UserMailboxesByUserMailboxIdSettingsSignatures,
            Endpoint::GetMailV1UserMailboxesByUserMailboxIdSettingsSendAs,
            Endpoint::PostMailV1UserMailboxesByUserMailboxIdTemplates,
            Endpoint::DeleteMailV1UserMailboxesByUserMailboxIdTemplatesByTemplateId,
            Endpoint::GetMailV1UserMailboxesByUserMailboxIdTemplatesByTemplateId,
            Endpoint::GetMailV1UserMailboxesByUserMailboxIdTemplates,
            Endpoint::PutMailV1UserMailboxesByUserMailboxIdTemplatesByTemplateId,
        ],
        "passport" => &[Endpoint::PutPassportV1Password],
        "performance" => &[
            Endpoint::PostPerformanceV1ReviewDatasQuery,
            Endpoint::GetPerformanceV1Semesters,
            Endpoint::PostPerformanceV1StageTasksFindByPage,
            Endpoint::PostPerformanceV1StageTasksFindByUserList,
        ],
        "security_and_compliance" => &[
            Endpoint::GetSecurityAndComplianceV1MultiGeoEntityTenant,
            Endpoint::PostSecurityAndComplianceV1UserMigrationsCancel,
            Endpoint::PostSecurityAndComplianceV1UserMigrations,
            Endpoint::GetSecurityAndComplianceV1UserMigrationsByUserId,
            Endpoint::PostSecurityAndComplianceV1UserMigrationsSearch,
        ],
        "spark" => &[
            Endpoint::PostSparkV1Apps,
            Endpoint::GetSparkV1AppsByAppIdAccessScope,
            Endpoint::PostSparkV1Icon,
            Endpoint::PatchSparkV1AppsByAppId,
            Endpoint::PutSparkV1AppsByAppIdAccessScope,
            Endpoint::PostSparkV1AppsByAppIdUploadAndReleaseHtmlCode,
            Endpoint::GetSparkV1AppsByAppIdEnumsByEnumName,
            Endpoint::GetSparkV1AppsByAppIdEnums,
            Endpoint::GetSparkV1AppsByAppIdStorage,
            Endpoint::PostSparkV1AppsByAppIdStorageUpload,
            Endpoint::PostSparkV1AppsByAppIdStorageUploadComplete,
            Endpoint::PostSparkV1AppsByAppIdStorageUploadInitialize,
            Endpoint::PostSparkV1AppsByAppIdStorageUploadPart,
            Endpoint::PatchSparkV1AppsByAppIdTablesByTableNameRecordsBatchUpdate,
            Endpoint::DeleteSparkV1AppsByAppIdTablesByTableNameRecords,
            Endpoint::GetSparkV1AppsByAppIdTablesByTableNameRecords,
            Endpoint::PatchSparkV1AppsByAppIdTablesByTableNameRecords,
            Endpoint::PostSparkV1AppsByAppIdTablesByTableNameRecords,
            Endpoint::GetSparkV1AppsByAppIdViewsByViewNameRecords,
            Endpoint::PostSparkV1DirectoryUserIdConvert,
        ],
        "task" => &[
            Endpoint::PostTaskV2TasksByTaskGuidSetAncestorTask,
            Endpoint::PostTaskV2TaskV2TaskSubscription,
        ],
        _ => return None,
    };
    endpoints.iter().find_map(|endpoint| {
        let meta = endpoint.meta();
        if meta.method != *method {
            return None;
        }
        let template = meta.path.strip_prefix("/open-apis/")?;
        let mut segments = route.split('/');
        for part in template.split('/') {
            let value = segments.next()?;
            if value.is_empty() || (!part.starts_with(':') && value != part) {
                return None;
            }
        }
        segments.next().is_none().then_some(meta.path)
    })
}
