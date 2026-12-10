import { openUrl } from "./api";

/** Opens a new issue on the project's GitHub page with `text` filled in. */
export function openFeedback({ text }: { text: string }) {
  void openUrl(`https://github.com/imanimal/lobby/issues/new?body=${encodeURIComponent(text)}`);
}
