<template>
  <el-config-provider :locale="zhCn">
  <div class="follow-up-panel" v-loading="loading">
    <TaskWorkspaceLayout
      namespace="follow-up"
      :detail-open="selected !== null"
      @close-detail="selectedId = null"
    >
      <template #switch><slot name="view-switch" /></template>
      <template #sidebar>
        <div class="follow-up-sidebar-content">
          <div class="section-grid">
            <button
              v-for="section in sections"
              :key="section.key"
              class="section-card"
              :class="{
                active: activeGroup === section.key,
                'tone-warning': section.key === 'due' && sectionCounts.due > 0,
                'tone-danger': section.key === 'overdue' && sectionCounts.overdue > 0,
              }"
              @click="selectSection(section.key)"
            >
              <span class="section-number">{{ sectionCounts[section.key] }}</span>
              <span class="section-label">{{ section.label }}</span>
            </button>
          </div>
          <div class="sidebar-filter-title">筛选</div>
          <el-select v-model="filters.personId" clearable placeholder="全部责任人" size="small">
            <el-option
              v-for="person in assignees"
              :key="person.id"
              :label="person.name"
              :value="person.id"
            />
          </el-select>
          <el-select v-model="filters.priority" clearable placeholder="全部优先级" size="small">
            <el-option
              v-for="priority in priorities"
              :key="priority"
              :label="priority"
              :value="priority"
            />
          </el-select>
          <el-select
            v-model="filters.attentionStatus"
            clearable
            placeholder="全部关注状态"
            size="small"
          >
            <el-option label="关注中" value="active" /><el-option label="已结束" value="ended" />
          </el-select>
        </div>
      </template>

      <template #toolbar>
        <div class="follow-up-toolbar">
          <el-input
            class="follow-up-search-input"
            v-model="filters.keyword"
            clearable
            placeholder="搜索标题、责任人、描述或进展"
          />
          <el-button :icon="Refresh" title="刷新" @click="refreshList" />
          <el-button type="primary" :icon="Plus" @click="startCreate">新增关注事项</el-button>
        </div>
      </template>
      <template #list>
        <div class="follow-up-scroll">
          <div class="group-heading">
            <span>{{ activeGroupLabel }}</span
            ><span>{{ sectionCounts[activeGroup] }}</span>
          </div>
          <el-empty v-if="!visibleItems.length" :description="emptyDescription" :image-size="72" />
          <el-dropdown
            v-for="item in visibleItems"
            :key="item.id"
            class="card-menu"
            trigger="contextmenu"
            @visible-change="(visible: boolean) => visible && selectItem(item.id)"
            @command="runCardCommand"
          >
            <button
              class="follow-up-card"
              :class="{ selected: selectedId === item.id, processed: processedLabel(item) !== null }"
              @click="selectItem(item.id)"
            >
              <span class="priority-stripe" :class="item.priority.toLowerCase()" aria-hidden="true" />
              <span class="card-main">
                <span class="card-title-row">
                  <strong :title="item.title">{{ item.title }}</strong>
                  <el-tag
                    v-if="processedLabel(item)"
                    class="processed-tag"
                    type="info"
                    size="small"
                    effect="plain"
                    >{{ processedLabel(item) }}</el-tag
                  >
                  <el-tag
                    class="priority-tag"
                    :class="item.priority.toLowerCase()"
                    size="small"
                    effect="plain"
                    >{{ item.priority }}</el-tag
                  >
                </span>
                <span class="card-meta"
                  ><span class="card-review" :class="{ due: isDue(item) }"
                    ><Calendar /><span>{{
                      item.attentionStatus === "active"
                        ? formatDateTime(item.reviewAt)
                        : resultLabel(item)
                    }}</span></span
                  ><span class="card-person"><User />{{ item.personName }}</span></span
                >
                <span
                  v-if="
                    item.latestProgress ||
                    isDue(item) ||
                    externalDeadlineReached(item) ||
                    item.links.length
                  "
                  class="card-supporting"
                >
                  <span
                    v-if="item.latestProgress"
                    class="latest-progress"
                    :title="item.latestProgress.content"
                    >{{ item.latestProgress.content }}</span
                  >
                  <span class="card-indicators">
                    <el-tag v-if="externalDeadlineReached(item)" type="danger" size="small" effect="plain"
                      >已超期</el-tag
                    >
                    <el-tag v-if="isDue(item)" type="warning" size="small" effect="plain"
                      >待复查</el-tag
                    >
                    <span v-if="item.links.length" class="link-summary"
                      ><Link />{{ item.links.length }} 个相关链接</span
                    >
                  </span>
                </span>
              </span>
            </button>
            <template #dropdown>
              <el-dropdown-menu>
                <el-dropdown-item command="edit">编辑</el-dropdown-item>
                <el-dropdown-item command="todo">创建任务</el-dropdown-item>
                <el-dropdown-item
                  v-if="item.attentionStatus === 'active'"
                  command="snooze"
                  >稍后提醒</el-dropdown-item
                >
                <el-dropdown-item divided class="danger-item" command="delete">删除</el-dropdown-item>
              </el-dropdown-menu>
            </template>
          </el-dropdown>
        </div>
      </template>

      <template #detail>
        <el-empty v-if="!selected" description="选择一项查看详情" :image-size="72" />
        <template v-else>
          <header class="detail-header">
            <div class="detail-title">
              <h2>{{ selected.title }}</h2>
              <div class="detail-status-row">
                <span>{{ selected.personName }}</span>
                <el-tag
                  size="small"
                  effect="plain"
                  :type="selected.attentionStatus === 'active' ? 'success' : 'info'"
                  >{{ selected.attentionStatus === "active" ? "关注中" : "已结束关注" }}</el-tag
                >
              </div>
            </div>
            <el-dropdown trigger="click">
              <el-button :icon="MoreFilled" circle title="更多操作" />
              <template #dropdown
                ><el-dropdown-menu>
                  <el-dropdown-item @click="startEdit">编辑</el-dropdown-item>
                  <el-dropdown-item @click="createTodoDraft">创建任务</el-dropdown-item>
                  <el-dropdown-item v-if="selected.attentionStatus === 'active'" @click="snooze"
                    >稍后提醒</el-dropdown-item
                  >
                  <el-dropdown-item divided class="danger-item" @click="removeItem"
                    >删除</el-dropdown-item
                  >
                </el-dropdown-menu></template
              >
            </el-dropdown>
          </header>
          <div class="detail-scroll">
            <dl class="detail-grid">
              <div>
                <dt>关注状态</dt>
                <dd>{{ selected.attentionStatus === "active" ? "关注中" : "已结束关注" }}</dd>
              </div>
              <div>
                <dt>复查时间</dt>
                <dd>
                  {{
                    selected.attentionStatus === "active"
                      ? formatDateTime(selected.reviewAt)
                      : "不再复查"
                  }}
                </dd>
              </div>
              <div>
                <dt>预计完成</dt>
                <dd>{{ formatDateTime(selected.expectedCompletionAt) }}</dd>
              </div>
              <div>
                <dt>优先级</dt>
                <dd>{{ selected.priority }}</dd>
              </div>
              <div>
                <dt>外部结果</dt>
                <dd>{{ externalResultLabel(selected) }}</dd>
              </div>
            </dl>
            <section v-if="selected.expectedOutcome" class="detail-section">
              <h3>预期结果</h3>
              <p>{{ selected.expectedOutcome }}</p>
            </section>
            <section v-if="selected.description" class="detail-section">
              <h3>描述</h3>
              <p class="pre-wrap">{{ selected.description }}</p>
            </section>
            <section v-if="selected.links.length" class="detail-section">
              <h3>相关链接</h3>
              <button
                v-for="link in selected.links"
                :key="link.id ?? link.url"
                class="text-link"
                @click="openUrl(link.url)"
              >
                <Link />{{ link.title || link.url }}
              </button>
            </section>
            <section class="detail-section timeline-section">
              <div class="section-title-row">
                <h3>进展时间线</h3>
                <el-button
                  v-if="selected.attentionStatus === 'active'"
                  size="small"
                  @click="addProgress"
                  >记录进展</el-button
                >
              </div>
              <el-empty
                v-if="!selected.progress.length"
                description="暂无进展记录"
                :image-size="56"
              >
                <el-button
                  v-if="selected.attentionStatus === 'active'"
                  size="small"
                  @click="addProgress"
                  >记录第一条进展</el-button
                >
              </el-empty>
              <div v-for="entry in selected.progress" :key="entry.id" class="timeline-entry">
                <span class="timeline-dot" />
                <div>
                  <div class="timeline-meta">
                    <strong>{{ progressKindLabel(entry.kind) }}</strong
                    ><span>{{ formatDateTime(entry.occurredAt) }}</span>
                  </div>
                  <p>{{ entry.content }}</p>
                </div>
                <el-dropdown v-if="entry.kind === 'progress'" trigger="click"
                  ><button class="icon-plain" title="编辑进展"><MoreFilled /></button
                  ><template #dropdown
                    ><el-dropdown-menu
                      ><el-dropdown-item @click="editProgress(entry)">编辑</el-dropdown-item
                      ><el-dropdown-item class="danger-item" @click="deleteProgress(entry)"
                        >删除</el-dropdown-item
                      ></el-dropdown-menu
                    ></template
                  ></el-dropdown
                >
              </div>
            </section>
          </div>
          <footer class="lifecycle-actions">
            <template v-if="selected.attentionStatus === 'active'">
              <el-button type="primary" @click="openLifecycle('continue')">继续关注</el-button>
              <el-button type="success" @click="openLifecycle('completed')">确认完成</el-button>
              <el-button type="warning" plain @click="openLifecycle('stop')">结束关注</el-button>
            </template>
            <el-button v-else type="primary" @click="openLifecycle('reopen')">重新关注</el-button>
          </footer>
        </template>
      </template>
    </TaskWorkspaceLayout>

    <el-dialog
      v-model="editVisible"
      :title="draft.id ? '编辑关注事项' : '新增关注事项'"
      width="min(620px, 92vw)"
      class="follow-up-edit-dialog"
      destroy-on-close
    >
      <el-form label-position="top" class="edit-form" @submit.prevent>
        <section class="form-block">
          <div class="form-block-title">基本内容</div>
          <el-form-item label="标题" required :error="formErrors.title"
            ><el-input
              v-model="draft.title"
              size="large"
              maxlength="120"
              placeholder="一句话描述要关注的事"
          /></el-form-item>
          <div class="form-grid">
            <el-form-item label="责任人" required :error="formErrors.personId"
              ><div class="person-field">
                <el-select v-model="draft.personId" filterable placeholder="选择人员名录"
                  ><el-option
                    v-for="person in assignees"
                    :key="person.id"
                    :label="person.name"
                    :value="person.id" /></el-select
                ><el-button :icon="Plus" title="新增人员" @click="quickAddPerson" /></div></el-form-item
            ><el-form-item label="优先级"
              ><el-select v-model="draft.priority"
                ><el-option
                  v-for="priority in priorities"
                  :key="priority"
                  :label="priority"
                  :value="priority"
                  ><span class="priority-option"
                    ><span class="priority-dot" :class="priority.toLowerCase()" />{{ priority }}</span
                  ></el-option
                ></el-select
            ></el-form-item>
          </div>
        </section>
        <section class="form-block">
          <div class="form-block-title">复查安排</div>
          <div class="schedule-grid">
            <el-form-item label="复查时间" :required="!editingEnded" :error="formErrors.reviewAt"
              ><div class="review-field">
                <div class="review-date-time">
                  <el-date-picker
                    v-model="draftReviewDate"
                    type="date"
                    value-format="YYYY-MM-DD"
                    placeholder="选择复查日期"
                    :disabled="editingEnded"
                  />
                  <el-time-select
                    v-model="draftReviewTime"
                    class="follow-up-review-time"
                    start="00:00"
                    step="00:15"
                    end="23:45"
                    placeholder="选择时间"
                    :clearable="false"
                    :disabled="editingEnded || !draftReviewDate"
                  />
                </div>
                <div class="review-shortcuts" role="group" aria-label="复查时间快捷选项">
                  <button
                    v-for="shortcut in shortcuts"
                    :key="shortcut.days"
                    type="button"
                    class="shortcut-chip"
                    :class="{ active: shortcutActive(shortcut.days) }"
                    :disabled="editingEnded"
                    @click="draft.reviewAt = quickReviewAt(shortcut.days)"
                  >
                    {{ shortcut.label }}
                  </button>
                </div>
              </div></el-form-item
            ><el-form-item label="预计完成时间"
              ><el-date-picker
                v-model="draft.expectedCompletionAt"
                class="block-picker"
                clearable
                type="date"
                value-format="YYYY-MM-DD"
                placeholder="可选"
            /></el-form-item>
          </div>
        </section>
        <section class="form-block">
          <div class="form-block-title">补充信息</div>
          <el-form-item label="预期结果"
            ><el-input v-model="draft.expectedOutcome" placeholder="达到什么状态算关注完成"
          /></el-form-item>
          <el-form-item label="描述"
            ><el-input
              v-model="draft.description"
              type="textarea"
              :rows="4"
              placeholder="背景、上下文或注意事项"
          /></el-form-item>
          <el-form-item label="相关链接"
            ><div class="links-editor">
              <div v-for="(link, index) in draft.links" :key="index" class="link-row">
                <el-input v-model="link.title" placeholder="标题（可选）" /><el-input
                  v-model="link.url"
                  placeholder="https://"
                /><el-button
                  class="link-remove"
                  text
                  :icon="Delete"
                  title="删除链接"
                  @click="draft.links.splice(index, 1)"
                />
              </div>
              <button
                type="button"
                class="add-link-btn"
                @click="draft.links.push({ title: '', url: '' })"
              >
                <el-icon><Plus /></el-icon>添加链接
              </button>
            </div></el-form-item
          >
        </section>
      </el-form>
      <template #footer
        ><el-button @click="editVisible = false">取消</el-button
        ><el-button class="save-button" type="primary" :loading="saving" @click="saveItem"
          >保存</el-button
        ></template
      >
    </el-dialog>

    <el-dialog
      v-model="progressVisible"
      :title="progressEditingId ? '编辑进展' : '记录进展'"
      width="500px"
    >
      <el-form label-position="top">
        <el-form-item label="进展" required>
          <!-- 记录进展可一键清空重写；编辑既有记录应保持聚焦，不给清空入口。 -->
          <el-input
            v-model="progressDraft"
            type="textarea"
            :rows="4"
            :clearable="!progressEditingId"
          />
        </el-form-item>
        <FollowUpQuickInputs
          :items="sortedQuickInputs"
          @add="addQuickInput"
          @use="useQuickInput($event, 'progress')"
          @edit="editQuickInput"
          @delete="deleteQuickInput"
        />
      </el-form>
      <template #footer>
        <el-button @click="progressVisible = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveProgress">保存</el-button>
      </template>
    </el-dialog>

    <!--
      两个类名不是样式钩子，而是测试定位用的：进展弹窗与生命周期弹窗关闭后都留在 DOM 中
      （只有编辑弹窗带 destroy-on-close），`.el-dialog` 的顺序会随打开历史变化，
      所以断言生命周期弹窗及其内容表单项时按各自的类名取。
    -->
    <el-dialog
      v-model="lifecycleVisible"
      :title="lifecycleTitle"
      width="500px"
      class="follow-up-lifecycle-dialog"
    >
      <el-form label-position="top">
        <el-form-item
          v-if="lifecycleMode !== 'reopen'"
          class="follow-up-lifecycle-content-form-item"
          :label="lifecycleMode === 'stop' ? '结束原因' : '进展或结果'"
          required
          :error="lifecycleErrors.content"
          ><el-input v-model="lifecycleContent" type="textarea" :rows="4" clearable
        /></el-form-item>
        <FollowUpQuickInputs
          v-if="lifecycleSupportsQuickInput"
          :items="sortedQuickInputs"
          @add="addQuickInput"
          @use="useQuickInput($event, 'lifecycle')"
          @edit="editQuickInput"
          @delete="deleteQuickInput"
        />
        <el-form-item
          v-if="lifecycleNeedsReview"
          label="新的复查时间"
          required
          :error="lifecycleErrors.reviewAt"
          ><div class="date-field">
            <div class="review-date-time">
              <el-date-picker
                v-model="lifecycleReviewDate"
                type="date"
                value-format="YYYY-MM-DD"
                placeholder="选择复查日期"
              />
              <el-time-select
                v-model="lifecycleReviewTime"
                class="follow-up-review-time"
                start="00:00"
                step="00:15"
                end="23:45"
                placeholder="选择时间"
                :clearable="false"
                :disabled="!lifecycleReviewDate"
              />
            </div>
            <el-button-group
              ><el-button
                v-for="shortcut in shortcuts"
                :key="shortcut.days"
                size="small"
                @click="lifecycleReviewAt = quickReviewAt(shortcut.days)"
                >{{ shortcut.label }}</el-button
              ></el-button-group
            >
          </div></el-form-item
        >
      </el-form>
      <template #footer
        ><el-button @click="lifecycleVisible = false">取消</el-button
        ><el-button type="primary" :loading="saving" @click="submitLifecycle"
          >确认</el-button
        ></template
      >
    </el-dialog>
  </div>
  </el-config-provider>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ElMessage, ElMessageBox } from "element-plus";
import zhCn from "element-plus/es/locale/lang/zh-cn";
import {
  Calendar,
  Delete,
  Link,
  MoreFilled,
  Plus,
  Refresh,
  User,
} from "@element-plus/icons-vue";
import { invokeToolByChannel } from "../../bridge/tauri";
import { APP_EVENTS } from "../../bridge/events";
import type {
  FollowUpDraft,
  FollowUpFilters,
  FollowUpGroup,
  FollowUpItem,
  FollowUpProgress,
  TodoAssignee,
} from "../../types/follow-up";
import {
  emptyFollowUpDraft,
  externalDeadlineReached,
  followUpGroup,
  followUpProcessedLabel,
  groupFollowUpItems,
  mergeProcessedFollowUpItems,
  quickReviewAt,
  type FollowUpProcessedMark,
} from "../../utils/followUp";
import { combineDateTimeParts, splitDateTimeParts } from "../../utils/todoSchedule";
import {
  appendFollowUpQuickInput,
  createDefaultFollowUpQuickInputs,
  deleteFollowUpQuickInput,
  editFollowUpQuickInput,
  FOLLOW_UP_QUICK_INPUT_MAX_LENGTH,
  FOLLOW_UP_QUICK_INPUTS_SETTING_KEY,
  parseFollowUpQuickInputs,
  recordFollowUpQuickInputUsage,
  sortFollowUpQuickInputs,
  type FollowUpQuickInput,
} from "../../utils/followUpQuickInputs";
import TaskWorkspaceLayout from "../todo/TaskWorkspaceLayout.vue";
import FollowUpQuickInputs from "./FollowUpQuickInputs.vue";

const emit = defineEmits<{
  createTodo: [item: FollowUpItem];
  dueCountChange: [count: number];
}>();
type FollowUpSectionKey = "all" | FollowUpGroup | "overdue";
let reminderUnlisten: UnlistenFn | null = null;
let loadSequence = 0;
let quickInputMutationQueue = Promise.resolve();
const loading = ref(true),
  saving = ref(false),
  items = ref<FollowUpItem[]>([]),
  assignees = ref<TodoAssignee[]>([]),
  selectedId = ref<number | null>(null),
  activeGroup = ref<FollowUpSectionKey>("all"),
  processedMarks = ref(new Map<number, FollowUpProcessedMark>()),
  editVisible = ref(false),
  progressVisible = ref(false),
  lifecycleVisible = ref(false);
const filters = reactive<FollowUpFilters>({
  keyword: "",
  personId: null,
  priority: null,
  attentionStatus: null,
});
const draft = reactive<FollowUpDraft>(emptyFollowUpDraft());
const formErrors = reactive({ title: "", personId: "", reviewAt: "" });
const lifecycleErrors = reactive({ content: "", reviewAt: "" });
const priorities = ["P0", "P1", "P2", "P3"] as const;
const shortcuts = [
  { label: "明天", days: 1 },
  { label: "3 天后", days: 3 },
  { label: "1 周后", days: 7 },
];
const sections: ReadonlyArray<{ key: FollowUpSectionKey; label: string }> = [
  { key: "all", label: "全部" },
  { key: "due", label: "待复查" },
  { key: "soon", label: "近期复查" },
  { key: "later", label: "以后复查" },
  { key: "ended", label: "已结束" },
  { key: "overdue", label: "已超期" },
];
const groups = computed(() => groupFollowUpItems(items.value));
const allItems = computed(() => [
  ...groups.value.due,
  ...groups.value.soon,
  ...groups.value.later,
  ...groups.value.ended,
]);
function isOverdue(item: FollowUpItem) {
  return item.attentionStatus === "active" && externalDeadlineReached(item);
}
const overdueItems = computed(() =>
  items.value
    .filter(isOverdue)
    .sort(
      (a, b) =>
        new Date(a.reviewAt ?? 0).getTime() - new Date(b.reviewAt ?? 0).getTime() || a.id - b.id,
    ),
);
const sectionCounts = computed<Record<FollowUpSectionKey, number>>(() => ({
  all: allItems.value.length,
  due: groups.value.due.length,
  soon: groups.value.soon.length,
  later: groups.value.later.length,
  ended: groups.value.ended.length,
  overdue: overdueItems.value.length,
}));
const visibleItems = computed(() => {
  if (activeGroup.value === "all") return allItems.value;
  const groupItems =
    activeGroup.value === "overdue"
      ? overdueItems.value
      : groups.value[activeGroup.value as FollowUpGroup];
  return mergeProcessedFollowUpItems(groupItems, items.value, processedMarks.value);
});
const selected = computed(() => items.value.find((item) => item.id === selectedId.value) ?? null);
function selectSection(key: FollowUpSectionKey) {
  activeGroup.value = key === "overdue" && activeGroup.value === "overdue" ? "all" : key;
}
const activeGroupLabel = computed(
  () => sections.find((section) => section.key === activeGroup.value)?.label ?? "",
);
const emptyDescription = computed(() =>
  filters.keyword || filters.personId || filters.priority || filters.attentionStatus
    ? "当前筛选条件下暂无关注事项"
    : activeGroup.value === "all"
      ? "暂无关注事项"
      : `${activeGroupLabel.value}暂无关注事项`,
);
const editingEnded = computed(() =>
  Boolean(draft.id && selected.value?.attentionStatus === "ended"),
);
type LifecycleMode = "continue" | "completed" | "stop" | "reopen";
/**
 * 三个内容型生命周期动作各自的固定默认内容：打开弹窗时直接写入输入框，用户可改、可清空。
 * 它刻意与「快速输入模板」池解耦：模板池怎么增删、怎么按使用频率重排都不会改变这里的预填，
 * 同一动作每次打开看到的初始内容因此完全可预期（重新关注不写内容，故没有默认文案）。
 */
const LIFECYCLE_DEFAULT_CONTENT: Record<"continue" | "completed" | "stop", string> = {
  continue: "正在处理中",
  completed: "已完成",
  stop: "已取消",
};
const lifecycleMode = ref<LifecycleMode>("continue"),
  lifecycleContent = ref(""),
  lifecycleReviewAt = ref("");
const progressDraft = ref("");
const progressEditingId = ref<number | null>(null);
const quickInputs = ref<FollowUpQuickInput[]>([]);
const sortedQuickInputs = computed(() => sortFollowUpQuickInputs(quickInputs.value));
function reviewPart(value: string, part: "date" | "time") {
  return splitDateTimeParts(value)[part];
}
function updateReviewPart(value: string, part: "date" | "time", nextPart: string) {
  if (!nextPart) return "";
  const current = splitDateTimeParts(value);
  const date = part === "date" ? nextPart : current.date;
  const time = part === "time" ? nextPart : current.time || "09:00";
  return combineDateTimeParts(date, time) ?? "";
}
const draftReviewDate = computed({
  get: () => reviewPart(draft.reviewAt, "date"),
  set: (value: string) => {
    draft.reviewAt = updateReviewPart(draft.reviewAt, "date", value);
  },
});
const draftReviewTime = computed({
  get: () => reviewPart(draft.reviewAt, "time"),
  set: (value: string) => {
    draft.reviewAt = updateReviewPart(draft.reviewAt, "time", value);
  },
});
/** 快捷项高亮：复查时间恰为「今天 + days」的上午 9:00（quickReviewAt 的默认值）时点亮。 */
function shortcutActive(days: number) {
  const parts = splitDateTimeParts(draft.reviewAt);
  if (!parts.date || parts.time !== "09:00") return false;
  const target = new Date();
  target.setDate(target.getDate() + days);
  const month = String(target.getMonth() + 1).padStart(2, "0");
  const day = String(target.getDate()).padStart(2, "0");
  return parts.date === `${target.getFullYear()}-${month}-${day}`;
}
const lifecycleReviewDate = computed({
  get: () => reviewPart(lifecycleReviewAt.value, "date"),
  set: (value: string) => {
    lifecycleReviewAt.value = updateReviewPart(lifecycleReviewAt.value, "date", value);
  },
});
const lifecycleReviewTime = computed({
  get: () => reviewPart(lifecycleReviewAt.value, "time"),
  set: (value: string) => {
    lifecycleReviewAt.value = updateReviewPart(lifecycleReviewAt.value, "time", value);
  },
});
const lifecycleSupportsQuickInput = computed(() =>
  ["continue", "completed", "stop"].includes(lifecycleMode.value),
);
const lifecycleNeedsReview = computed(
  () => lifecycleMode.value === "continue" || lifecycleMode.value === "reopen",
);
const lifecycleTitle = computed(
  () =>
    ({
      continue: "继续关注",
      completed: "确认完成",
      stop: "结束关注",
      reopen: "重新关注",
    })[lifecycleMode.value],
);

async function loadAssignees() {
  const result = await invokeToolByChannel<{ items: TodoAssignee[] }>(
    "tool:todo:assignee-list",
    {},
  );
  assignees.value = result.items;
}
function hasActiveFilters() {
  return Boolean(
    filters.keyword || filters.personId || filters.priority || filters.attentionStatus,
  );
}
function emitDueCount(result: FollowUpItem[]) {
  emit("dueCountChange", groupFollowUpItems(result).due.length);
}
async function loadDueCount() {
  const result = await invokeToolByChannel<FollowUpItem[]>("tool:follow-up:item-list", {});
  emitDueCount(result);
}
async function loadItems(refreshDueCount = false, keepProcessed = false) {
  const sequence = ++loadSequence;
  try {
    const result = await invokeToolByChannel<FollowUpItem[]>("tool:follow-up:item-list", {
      keyword: filters.keyword,
      personId: filters.personId,
      priority: filters.priority,
      attentionStatus: filters.attentionStatus,
    });
    if (sequence !== loadSequence) return;
    items.value = result;
    if (!keepProcessed) processedMarks.value.clear();
    if (!hasActiveFilters()) emitDueCount(result);
    else if (refreshDueCount) await loadDueCount();
    if (selectedId.value && !result.some((item) => item.id === selectedId.value))
      selectedId.value = null;
  } catch (error) {
    if (sequence !== loadSequence) return;
    ElMessage.error((error as Error).message || "加载关注事项失败");
  }
}
function refreshList() {
  void loadItems(true);
}
async function reloadSelected() {
  const id = selectedId.value;
  await loadItems(true, true);
  if (id) selectedId.value = id;
}
function selectItem(id: number) {
  selectedId.value = id;
}
function assignDraft(value: FollowUpDraft) {
  Object.assign(draft, value);
}
function clearFormErrors() {
  formErrors.title = "";
  formErrors.personId = "";
  formErrors.reviewAt = "";
}
function startCreate() {
  assignDraft(emptyFollowUpDraft());
  clearFormErrors();
  editVisible.value = true;
}
/** 预计完成时间已改为纯日期：编辑旧数据时把完整时间归一化为日期部分。 */
function completionDatePart(value: string | null): string {
  if (!value) return "";
  return splitDateTimeParts(value).date || value;
}
function startEdit() {
  if (!selected.value) return;
  clearFormErrors();
  assignDraft({
    id: selected.value.id,
    title: selected.value.title,
    description: selected.value.description,
    expectedOutcome: selected.value.expectedOutcome,
    priority: selected.value.priority,
    personId: selected.value.personId,
    reviewAt: selected.value.reviewAt ?? "",
    expectedCompletionAt: completionDatePart(selected.value.expectedCompletionAt),
    links: selected.value.links.map((link) => ({ ...link })),
  });
  editVisible.value = true;
}
async function saveItem() {
  formErrors.title = draft.title.trim() ? "" : "请输入标题";
  formErrors.personId = draft.personId ? "" : "请选择责任人";
  formErrors.reviewAt = editingEnded.value || draft.reviewAt ? "" : "请选择复查时间";
  if (formErrors.title || formErrors.personId || formErrors.reviewAt) return;
  saving.value = true;
  try {
    const channel = draft.id ? "tool:follow-up:item-update" : "tool:follow-up:item-create";
    const saved = await invokeToolByChannel<FollowUpItem>(channel, { ...draft });
    editVisible.value = false;
    selectedId.value = saved.id;
    await loadItems(true, true);
    if (draft.id) markProcessedAfterSave(draft.id, "updated");
    ElMessage.success(draft.id ? "关注事项已更新" : "关注事项已创建");
  } catch (error) {
    ElMessage.error((error as Error).message || "保存失败");
  } finally {
    saving.value = false;
  }
}
async function quickAddPerson() {
  try {
    const { value } = await ElMessageBox.prompt("输入人员名称", "新增人员", {
      inputValidator: (value) => Boolean(value.trim()) || "名称不能为空",
    });
    const result = await invokeToolByChannel<{ id: number }>("tool:todo:assignee-upsert", {
      name: value.trim(),
    });
    await loadAssignees();
    draft.personId = result.id;
  } catch (error) {
    if (error !== "cancel" && error !== "close")
      ElMessage.error((error as Error).message || "新增人员失败");
  }
}
function openLifecycle(mode: LifecycleMode) {
  lifecycleMode.value = mode;
  lifecycleContent.value = mode === "reopen" ? "" : LIFECYCLE_DEFAULT_CONTENT[mode];
  lifecycleReviewAt.value = quickReviewAt(1);
  lifecycleErrors.content = "";
  lifecycleErrors.reviewAt = "";
  lifecycleVisible.value = true;
}
async function submitLifecycle() {
  if (!selected.value) return;
  lifecycleErrors.content =
    lifecycleMode.value === "reopen" || lifecycleContent.value.trim() ? "" : "请输入内容";
  lifecycleErrors.reviewAt =
    !lifecycleNeedsReview.value || lifecycleReviewAt.value ? "" : "请选择新的复查时间";
  if (lifecycleErrors.content || lifecycleErrors.reviewAt) return;
  const channels = {
    continue: "tool:follow-up:continue",
    completed: "tool:follow-up:confirm-completed",
    stop: "tool:follow-up:stop",
    reopen: "tool:follow-up:reopen",
  } as const;
  saving.value = true;
  try {
    const itemId = selected.value.id;
    await invokeToolByChannel(channels[lifecycleMode.value], {
      id: itemId,
      content: lifecycleContent.value,
      reviewAt: lifecycleReviewAt.value,
    });
    lifecycleVisible.value = false;
    await reloadSelected();
    markProcessedAfterSave(itemId, lifecycleProcessedMark(lifecycleMode.value));
    ElMessage.success("状态已更新");
  } catch (error) {
    ElMessage.error((error as Error).message || "状态更新失败");
  } finally {
    saving.value = false;
  }
}

/**
 * 就地已处理：保存后事项若离开当前视图，不切换视图，改为就地淡化标记；
 * 若保存后仍留在（或回到）当前视图，则清除标记按真实分组呈现。
 * 已超期是过滤视图而非分组，离开与否按"仍在关注且已超期"判断。
 */
function viewContains(item: FollowUpItem) {
  if (activeGroup.value === "overdue") return isOverdue(item);
  return followUpGroup(item) === activeGroup.value;
}
function markProcessedAfterSave(itemId: number, mark: FollowUpProcessedMark) {
  const current = items.value.find((item) => item.id === itemId);
  if (current && activeGroup.value !== "all" && !viewContains(current))
    processedMarks.value.set(itemId, mark);
  else processedMarks.value.delete(itemId);
}
function lifecycleProcessedMark(mode: LifecycleMode): FollowUpProcessedMark {
  if (mode === "continue") return "continued";
  if (mode === "reopen") return "reopened";
  return "ended";
}
function processedLabel(item: FollowUpItem): string | null {
  const mark = processedMarks.value.get(item.id);
  return mark ? followUpProcessedLabel(mark) : null;
}
function openProgress(entry?: FollowUpProgress) {
  progressEditingId.value = entry?.id ?? null;
  progressDraft.value = entry?.content ?? "";
  progressVisible.value = true;
}
function addProgress() {
  openProgress();
}
function editProgress(entry: FollowUpProgress) {
  openProgress(entry);
}
async function saveProgress() {
  const itemId = selected.value?.id;
  const content = progressDraft.value.trim();
  if (!itemId || !content) {
    ElMessage.warning("请输入进展内容");
    return;
  }
  saving.value = true;
  try {
    if (progressEditingId.value) {
      await invokeToolByChannel("tool:follow-up:progress-update", {
        progressId: progressEditingId.value,
        content,
      });
    } else {
      await invokeToolByChannel("tool:follow-up:progress-add", { id: itemId, content });
    }
    progressVisible.value = false;
    await reloadSelected();
  } catch (error) {
    ElMessage.error((error as Error).message || "保存进展失败");
  } finally {
    saving.value = false;
  }
}
function quickInputValidation(value: string, editingId?: string) {
  const text = value.trim();
  if (!text) return "内容不能为空";
  if (text.length > FOLLOW_UP_QUICK_INPUT_MAX_LENGTH)
    return `最多 ${FOLLOW_UP_QUICK_INPUT_MAX_LENGTH} 个字符`;
  if (quickInputs.value.some((item) => item.id !== editingId && item.text === text))
    return "内容不能重复";
  return true;
}
async function persistQuickInputs(items: FollowUpQuickInput[]) {
  await invokeToolByChannel("tool:settings:set", {
    key: FOLLOW_UP_QUICK_INPUTS_SETTING_KEY,
    value: JSON.stringify(items),
  });
  quickInputs.value = items;
}
function mutateQuickInputs(
  mutation: (current: FollowUpQuickInput[]) => FollowUpQuickInput[],
): Promise<void> {
  const operation = quickInputMutationQueue.then(async () => {
    const next = mutation(quickInputs.value);
    await persistQuickInputs(next);
  });
  quickInputMutationQueue = operation.catch(() => undefined);
  return operation;
}
async function loadQuickInputs() {
  try {
    const stored = await invokeToolByChannel("tool:settings:get", {
      key: FOLLOW_UP_QUICK_INPUTS_SETTING_KEY,
    });
    const parsed = parseFollowUpQuickInputs(stored);
    if (parsed !== null) {
      quickInputs.value = parsed;
      return;
    }
    await persistQuickInputs(createDefaultFollowUpQuickInputs(Date.now()));
  } catch (error) {
    ElMessage.error((error as Error).message || "加载快速输入失败");
  }
}
async function addQuickInput() {
  try {
    const { value } = await ElMessageBox.prompt("输入快速内容", "添加快速输入", {
      inputType: "textarea",
      inputValidator: (candidate) => quickInputValidation(candidate),
    });
    await mutateQuickInputs((current) => [
      ...current,
      {
        id: crypto.randomUUID(),
        text: value.trim(),
        usageCount: 0,
        lastUsedAt: null,
        createdAt: Date.now(),
      },
    ]);
  } catch (error) {
    if (error !== "cancel" && error !== "close")
      ElMessage.error((error as Error).message || "添加快速输入失败");
  }
}
async function editQuickInput(item: FollowUpQuickInput) {
  try {
    const { value } = await ElMessageBox.prompt("修改快速内容", "编辑快速输入", {
      inputType: "textarea",
      inputValue: item.text,
      inputValidator: (candidate) => quickInputValidation(candidate, item.id),
    });
    await mutateQuickInputs((current) => editFollowUpQuickInput(current, item.id, value.trim()));
  } catch (error) {
    if (error !== "cancel" && error !== "close")
      ElMessage.error((error as Error).message || "编辑快速输入失败");
  }
}
async function deleteQuickInput(item: FollowUpQuickInput) {
  try {
    await ElMessageBox.confirm("确定删除这条快速输入吗？", "删除快速输入", {
      type: "warning",
    });
    await mutateQuickInputs((current) => deleteFollowUpQuickInput(current, item.id));
  } catch (error) {
    if (error !== "cancel" && error !== "close")
      ElMessage.error((error as Error).message || "删除快速输入失败");
  }
}
async function useQuickInput(item: FollowUpQuickInput, target: "progress" | "lifecycle") {
  if (target === "progress")
    progressDraft.value = appendFollowUpQuickInput(progressDraft.value, item.text);
  else lifecycleContent.value = appendFollowUpQuickInput(lifecycleContent.value, item.text);
  const usedAt = Date.now();
  try {
    await mutateQuickInputs((current) => recordFollowUpQuickInputUsage(current, item.id, usedAt));
  } catch (error) {
    ElMessage.error((error as Error).message || "保存快速输入使用记录失败");
  }
}
async function deleteProgress(entry: FollowUpProgress) {
  try {
    await ElMessageBox.confirm("确定删除这条进展记录吗？", "删除进展", { type: "warning" });
    await invokeToolByChannel("tool:follow-up:progress-delete", { progressId: entry.id });
    await reloadSelected();
  } catch (error) {
    if (error !== "cancel" && error !== "close")
      ElMessage.error((error as Error).message || "删除进展失败");
  }
}
async function snooze() {
  if (!selected.value) return;
  try {
    await invokeToolByChannel("tool:follow-up:item-snooze", { id: selected.value.id, minutes: 60 });
    await reloadSelected();
    ElMessage.success("将在 1 小时后再次提醒");
  } catch (error) {
    ElMessage.error((error as Error).message || "稍后提醒失败");
  }
}
async function removeItem() {
  if (!selected.value) return;
  try {
    await ElMessageBox.confirm(
      `确定删除“${selected.value.title}”及全部进展记录吗？`,
      "删除关注事项",
      { type: "warning" },
    );
    await invokeToolByChannel("tool:follow-up:item-delete", { id: selected.value.id });
    selectedId.value = null;
    await loadItems(true);
    ElMessage.success("关注事项已删除");
  } catch (error) {
    if (error !== "cancel" && error !== "close")
      ElMessage.error((error as Error).message || "删除失败");
  }
}
function createTodoDraft() {
  if (selected.value) emit("createTodo", selected.value);
}
/** 列表卡片右键菜单：打开时已选中对应条目，动作与详情页「更多操作」一致。 */
function runCardCommand(command: "edit" | "todo" | "snooze" | "delete") {
  if (command === "edit") startEdit();
  else if (command === "todo") createTodoDraft();
  else if (command === "snooze") void snooze();
  else void removeItem();
}
function formatDateTime(value: string | null) {
  if (!value) return "未设置";
  if (/^\d{4}-\d{2}-\d{2}$/.test(value)) {
    const date = new Date(`${value}T00:00:00`);
    return Number.isNaN(date.getTime())
      ? value
      : new Intl.DateTimeFormat("zh-CN", {
          year: "numeric",
          month: "2-digit",
          day: "2-digit",
        }).format(date);
  }
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? value
    : new Intl.DateTimeFormat("zh-CN", {
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
        hour12: false,
      }).format(date);
}
function resultLabel(item: FollowUpItem) {
  const externalResult = externalResultLabel(item);
  if (externalResult !== "结果未知") return externalResult;
  return item.attentionStatus === "ended" ? "已结束关注" : "结果未知";
}
function externalResultLabel(item: FollowUpItem) {
  if (item.externalResult === "completed") return "已完成";
  if (item.externalResult === "canceled") return "已取消";
  return "结果未知";
}
function progressKindLabel(kind: FollowUpProgress["kind"]) {
  return {
    progress: "进展记录",
    continued: "继续关注",
    completed: "确认完成",
    canceled: "确认取消",
    stopped_following: "结束关注",
    reopened: "重新关注",
  }[kind];
}
function isDue(item: FollowUpItem) {
  return item.attentionStatus === "active" && followUpGroup(item) === "due";
}
async function openUrl(url: string) {
  try {
    await invokeToolByChannel("tool:todo:open-link", { url });
  } catch (error) {
    ElMessage.error((error as Error).message || "打开链接失败");
  }
}
async function focus(itemId: number | null, dueOnly = false) {
  activeGroup.value = "due";
  if (itemId) {
    if (!items.value.some((item) => item.id === itemId)) await loadItems();
    selectedId.value = items.value.some((item) => item.id === itemId) ? itemId : null;
    if (!dueOnly && selected.value) activeGroup.value = followUpGroup(selected.value);
  }
}
watch(filters, () => void loadItems(false, true), { deep: true });
watch(activeGroup, () => processedMarks.value.clear());
watch(
  () => draft.title,
  () => (formErrors.title = ""),
);
watch(
  () => draft.personId,
  () => (formErrors.personId = ""),
);
watch(
  () => draft.reviewAt,
  () => (formErrors.reviewAt = ""),
);
watch(lifecycleContent, () => (lifecycleErrors.content = ""));
watch(lifecycleReviewAt, () => (lifecycleErrors.reviewAt = ""));
onMounted(async () => {
  try {
    await Promise.all([loadAssignees(), loadItems(true), loadQuickInputs()]);
  } catch (error) {
    ElMessage.error((error as Error).message || "加载关注事项失败");
  } finally {
    loading.value = false;
  }
  try {
    reminderUnlisten = await listen(APP_EVENTS.FOLLOW_UP_REVIEW_DUE, () => void loadItems(true));
  } catch (error) {
    reminderUnlisten = null;
    ElMessage.error((error as Error).message || "关注事项提醒监听失败");
  }
});
onBeforeUnmount(() => {
  reminderUnlisten?.();
  reminderUnlisten = null;
});
defineExpose({ focus, loadItems });
</script>

<style scoped>
.follow-up-panel {
  height: 100%;
  min-height: 0;
  color: var(--lc-text);
}
.follow-up-sidebar-content {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.section-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 8px;
}
.section-card {
  border: 1px solid var(--lc-border-subtle);
  background: var(--lc-surface-2);
  border-radius: 6px;
  padding: 10px 8px 8px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  cursor: pointer;
  transition:
    background-color 0.2s ease,
    border-color 0.2s ease;
}
.section-card:hover {
  border-color: var(--lc-accent);
}
.section-card.active {
  background: var(--lc-accent-dim);
  border-color: var(--lc-accent);
}
.section-card.active .section-label {
  color: var(--lc-accent);
}
.section-number {
  font-family: var(--lc-font-display);
  font-size: 20px;
  font-weight: 700;
  line-height: 1.1;
  color: var(--lc-text);
  font-variant-numeric: tabular-nums;
}
.section-label {
  font-family: var(--lc-font-body);
  font-size: 11px;
  color: var(--lc-text-muted);
  letter-spacing: 0.3px;
}
.section-card.tone-warning .section-number {
  color: var(--lc-warning);
}
.section-card.tone-danger .section-number {
  color: var(--lc-danger);
}
.sidebar-filter-title {
  font-family: var(--lc-font-display);
  font-size: 11px;
  font-weight: 700;
  color: var(--lc-text-muted);
  letter-spacing: 0.8px;
  margin: 6px 2px 0;
}
.follow-up-toolbar {
  width: 100%;
  display: grid;
  grid-template-columns: minmax(160px, 1fr) auto auto;
  align-items: center;
  gap: 8px;
}
.follow-up-search-input {
  height: 40px;
}
.follow-up-search-input :deep(.el-input__wrapper) {
  height: 40px;
  min-height: 40px;
  box-sizing: border-box;
}
.follow-up-scroll,
.detail-scroll {
  min-height: 0;
  overflow: auto;
}
.follow-up-scroll {
  flex: 1;
  padding-right: 4px;
}
.card-menu {
  display: block;
  width: 100%;
}
.detail-scroll {
  padding: 16px 20px;
}
.group-heading {
  display: flex;
  justify-content: space-between;
  font-size: 13px;
  font-weight: 700;
  color: var(--lc-text-secondary);
  margin-bottom: 10px;
}
.follow-up-card {
  position: relative;
  width: 100%;
  display: block;
  text-align: left;
  border: 1px solid var(--lc-border);
  background: var(--lc-surface-1);
  border-radius: 6px;
  padding: 12px 12px 12px 16px;
  margin-bottom: 8px;
  cursor: pointer;
  overflow: hidden;
  font: inherit;
  color: inherit;
  transition:
    border-color 160ms ease,
    background-color 160ms ease;
}
.follow-up-card:hover,
.follow-up-card.selected {
  border-color: var(--lc-border-active);
  background: var(--lc-accent-dim);
}
.follow-up-card.processed {
  opacity: 0.55;
}
.follow-up-card.processed:hover,
.follow-up-card.processed.selected {
  opacity: 0.85;
}
.follow-up-card:focus-visible {
  outline: 2px solid var(--lc-accent);
  outline-offset: 2px;
}
.priority-stripe {
  position: absolute;
  inset: 0 auto 0 0;
  width: 4px;
  background: var(--lc-text-muted);
}
.priority-stripe.p0 {
  background: var(--lc-danger);
}
.priority-stripe.p1 {
  background: var(--lc-warning);
}
.priority-stripe.p2 {
  background: var(--lc-accent);
}
.priority-stripe.p3 {
  background: var(--lc-text-muted);
}
.card-main {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.card-title-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
.card-title-row strong {
  min-width: 0;
  font-size: 14px;
  line-height: 20px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.priority-tag {
  flex: 0 0 auto;
  min-width: 34px;
  justify-content: center;
  font-variant-numeric: tabular-nums;
}
.processed-tag {
  flex: 0 0 auto;
}
.priority-tag.p0 {
  color: var(--lc-danger);
  border-color: var(--lc-border-hover);
  background: var(--lc-surface-2);
}
.priority-tag.p1 {
  color: var(--lc-warning);
  border-color: var(--lc-border-hover);
  background: var(--lc-surface-2);
}
.card-meta {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  align-items: center;
  gap: 8px 12px;
  min-width: 0;
  font-size: 12px;
  color: var(--lc-text-secondary);
}
.card-review {
  font-weight: 600;
  color: var(--lc-text-secondary);
}
.card-review.due {
  color: var(--lc-warning);
}
.card-meta span,
.link-summary,
.text-link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.card-meta span {
  min-width: 0;
}
.card-person {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.card-meta svg,
.link-summary svg {
  width: 14px;
  height: 14px;
  flex: 0 0 14px;
}
.card-supporting {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  min-width: 0;
  padding-top: 7px;
  border-top: 1px solid var(--lc-border-subtle);
}
.latest-progress {
  min-width: 0;
  flex: 1;
  font-size: 12px;
  color: var(--lc-text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.card-indicators {
  display: inline-flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  flex: 0 0 auto;
}
.link-summary {
  font-size: 11px;
  color: var(--lc-text-muted);
  white-space: nowrap;
}
.detail-header {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  padding: 16px 18px;
  border-bottom: 1px solid var(--lc-border);
}
.detail-title {
  min-width: 0;
  flex: 1;
}
.detail-header h2 {
  font-size: 17px;
  margin: 0 0 5px;
  overflow-wrap: anywhere;
}
.detail-status-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--lc-text-muted);
}
.detail-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
  margin: 0 0 18px;
}
.detail-grid div {
  background: var(--lc-surface-2);
  padding: 10px;
  border-radius: 5px;
}
.detail-grid dt {
  font-size: 11px;
  color: var(--lc-text-muted);
}
.detail-grid dd {
  font-size: 13px;
  margin: 4px 0 0;
}
.detail-section {
  border-top: 1px solid var(--lc-border-subtle);
  padding: 15px 0;
}
.detail-section h3 {
  font-size: 13px;
  margin: 0 0 9px;
}
.detail-section p {
  font-size: 13px;
  line-height: 1.6;
  margin: 0;
}
.pre-wrap {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.text-link {
  border: 0;
  background: transparent;
  color: var(--lc-accent);
  padding: 3px 0;
  cursor: pointer;
  max-width: 100%;
  overflow-wrap: anywhere;
}
.section-title-row,
.timeline-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.timeline-entry {
  display: grid;
  grid-template-columns: 10px minmax(0, 1fr) auto;
  gap: 8px;
  padding: 10px 0;
}
.timeline-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--lc-accent);
  margin-top: 5px;
}
.timeline-meta {
  gap: 8px;
  font-size: 11px;
  color: var(--lc-text-muted);
}
.timeline-entry p {
  margin: 4px 0 0;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.icon-plain {
  border: 0;
  background: transparent;
  color: var(--lc-text-muted);
  cursor: pointer;
}
.lifecycle-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
  padding: 12px 16px;
  border-top: 1px solid var(--lc-border);
}
/* ---------- 新增/编辑弹窗：Teleport 到 body，外壳样式需 :global ---------- */
:global(.follow-up-edit-dialog) {
  --el-dialog-padding-primary: 0px;
}
:global(.follow-up-edit-dialog .el-dialog__header) {
  padding: 18px 22px 14px;
  border-bottom: 1px solid var(--lc-border-subtle);
}
:global(.follow-up-edit-dialog .el-dialog__title) {
  font-size: 17px;
  letter-spacing: 0.2px;
}
:global(.follow-up-edit-dialog .el-dialog__headerbtn) {
  top: 15px;
  right: 14px;
  width: 32px;
  height: 32px;
  border-radius: 8px;
  transition: background-color var(--lc-duration) var(--lc-ease);
}
:global(.follow-up-edit-dialog .el-dialog__headerbtn:hover) {
  background: var(--lc-surface-2);
}
:global(.follow-up-edit-dialog .el-dialog__body) {
  padding: 20px 22px 8px;
}
:global(.follow-up-edit-dialog .el-dialog__footer) {
  padding: 14px 22px 18px;
  border-top: 1px solid var(--lc-border-subtle);
}
.edit-form :deep(.el-form-item) {
  margin-bottom: 16px;
}
.edit-form :deep(.el-form-item__label) {
  margin-bottom: 0;
  font-size: 12px;
  font-weight: 600;
  line-height: 1.2;
  letter-spacing: 0.2px;
  color: var(--lc-text-secondary);
  padding-bottom: 7px;
}
.edit-form .form-block:last-child .el-form-item:last-child {
  margin-bottom: 0;
}
.form-block + .form-block {
  margin-top: 2px;
  padding-top: 14px;
  border-top: 1px solid var(--lc-border-subtle);
}
.form-block-title {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 0 0 12px;
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.5px;
  color: var(--lc-text-muted);
}
.form-block-title::before {
  content: "";
  width: 3px;
  height: 11px;
  border-radius: 2px;
  background: var(--lc-accent);
}
.priority-option {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.priority-dot {
  flex: 0 0 8px;
  width: 8px;
  height: 8px;
  border-radius: 50%;
}
.priority-dot.p0 {
  background: var(--lc-danger);
}
.priority-dot.p1 {
  background: var(--lc-warning);
}
.priority-dot.p2 {
  background: var(--lc-accent);
}
.priority-dot.p3 {
  background: var(--lc-text-muted);
}
.form-grid {
  display: grid;
  grid-template-columns: 2fr 1fr;
  gap: 12px;
}
.schedule-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr);
  gap: 12px;
}
.person-field,
.date-field {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}
.date-field {
  flex-wrap: wrap;
}
/* 生命周期弹窗：日期时间与快捷按钮同行 */
.date-field .review-date-time {
  display: grid;
  grid-template-columns: minmax(170px, 1fr) 112px;
  gap: 8px;
  min-width: 300px;
  flex: 1;
}
/* 新增/编辑弹窗：日期框收窄、紧贴时间框，快捷选项换行置于下方 */
.review-field {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
  width: 100%;
}
.review-field .review-date-time {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 106px;
  gap: 6px;
  width: 100%;
}
.review-date-time .el-date-editor,
.review-date-time .el-select {
  width: 100%;
}
.person-field .el-select,
.date-field .el-date-editor {
  flex: 1;
}
.block-picker {
  width: 100%;
}
.review-shortcuts {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  flex: 0 0 auto;
  padding: 3px;
  background: var(--lc-surface-2);
  border: 1px solid var(--lc-border-subtle);
  border-radius: 8px;
}
.shortcut-chip {
  border: 0;
  background: transparent;
  font-family: inherit;
  font-size: 12px;
  line-height: 1;
  color: var(--lc-text-secondary);
  padding: 6px 10px;
  border-radius: 6px;
  cursor: pointer;
  white-space: nowrap;
  transition:
    background-color 120ms var(--lc-ease),
    color 120ms var(--lc-ease),
    box-shadow 120ms var(--lc-ease);
}
.shortcut-chip:hover {
  color: var(--lc-accent);
}
.shortcut-chip.active {
  color: var(--lc-accent);
  font-weight: 600;
  background: var(--lc-surface-1);
  box-shadow: var(--lc-shadow-sm);
}
.shortcut-chip:disabled {
  cursor: not-allowed;
  color: var(--lc-text-muted);
  opacity: 0.55;
  box-shadow: none;
}
.links-editor {
  width: 100%;
}
.link-row {
  display: grid;
  grid-template-columns: 0.7fr 1.3fr auto;
  gap: 8px;
  margin-bottom: 8px;
}
.link-remove {
  color: var(--lc-text-muted);
}
.link-remove:hover {
  color: var(--lc-danger);
}
.add-link-btn {
  width: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 7px 12px;
  border: 1px dashed var(--lc-border-hover);
  border-radius: 8px;
  background: transparent;
  color: var(--lc-text-secondary);
  font-family: inherit;
  font-size: 13px;
  cursor: pointer;
  transition:
    color 120ms var(--lc-ease),
    border-color 120ms var(--lc-ease),
    background-color 120ms var(--lc-ease);
}
.add-link-btn:hover {
  color: var(--lc-accent);
  border-color: var(--lc-accent);
  background: var(--lc-accent-dim);
}
.add-link-btn svg {
  width: 14px;
  height: 14px;
}
.save-button {
  min-width: 88px;
}
@media (max-width: 540px) {
  .form-grid,
  .schedule-grid {
    grid-template-columns: 1fr;
  }
}
:deep(.danger-item) {
  color: var(--lc-danger);
}
@container task-workspace (max-width: 640px) {
  .follow-up-toolbar {
    grid-template-columns: 1fr auto;
  }
  .follow-up-toolbar .el-button--primary {
    grid-column: 1/-1;
  }
  .card-meta {
    grid-template-columns: 1fr;
  }
  .card-supporting {
    align-items: flex-start;
    flex-direction: column;
  }
  .card-indicators {
    justify-content: flex-start;
  }
}
</style>
