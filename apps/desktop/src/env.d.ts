/// <reference types="vite/client" />

declare module "markdown-it-task-lists" {
  import type { MarkdownIt } from "markdown-it";

  // markdown-it 15 内置类型不再提供 PluginSimple 命名空间导出，改用等价函数类型。
  interface TaskListPluginOptions {
    enabled?: boolean;
    label?: boolean;
    labelAfter?: boolean;
  }

  const taskLists: (md: MarkdownIt, options?: TaskListPluginOptions) => void;
  export default taskLists;
}
