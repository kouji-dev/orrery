{{- define "orrery.labels" -}}
app.kubernetes.io/name: orrery
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ .Chart.Name }}-{{ .Chart.Version }}
{{- end -}}

{{/* Selector labels of one component: cloud, relay or node. The node's are
     what each session's NetworkPolicy lets in (K8sConfig::node_pods). */}}
{{- define "orrery.selector" -}}
app.kubernetes.io/name: orrery
app.kubernetes.io/instance: {{ .root.Release.Name }}
app.kubernetes.io/component: {{ .component }}
{{- end -}}

{{- define "orrery.name" -}}
{{ .root.Release.Name }}-{{ .component }}
{{- end -}}

{{- define "orrery.secretName" -}}
{{ .Values.secrets.existingSecret | default (printf "%s-env" .Release.Name) }}
{{- end -}}

{{- define "orrery.image" -}}
{{ .repository }}:{{ .tag }}
{{- end -}}

{{/* The hardened container every Orrery process runs in. */}}
{{- define "orrery.securityContext" -}}
allowPrivilegeEscalation: false
privileged: false
readOnlyRootFilesystem: true
runAsNonRoot: true
capabilities:
  drop: [ALL]
{{- end -}}

{{/* Whether the control plane's store is Postgres (it may run several replicas then). */}}
{{- define "orrery.cloudPostgres" -}}
{{- if or .Values.postgres.enabled .Values.cloud.databaseUrlSecret.name (hasPrefix "postgres" .Values.cloud.databaseUrl) -}}
true
{{- end -}}
{{- end -}}
