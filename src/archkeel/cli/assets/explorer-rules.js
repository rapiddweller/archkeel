import { fetchRules } from "./studio-api.js";
import { button, element, get } from "./studio-dom.js";
export async function showRules(cursor = "") {
    const panel = get("rule-verdicts");
    if (panel.hasAttribute("aria-busy"))
        return;
    panel.setAttribute("aria-busy", "true");
    try {
        const result = await fetchRules(cursor);
        const summary = get("rule-summary");
        summary.textContent = `Historical: ${result.verdict.label} · ${result.freshness}`;
        if (result.verdict.reason)
            summary.append(" · " + result.verdict.reason);
        const list = get("rule-rows");
        if (!cursor)
            list.replaceChildren();
        for (const row of result.items) {
            const item = element("li", `${row.rule}: ${row.label}`);
            if (row.reason)
                item.append(" · " + row.reason);
            list.append(item);
        }
        const next = result.next_cursor;
        get("rule-more").replaceChildren(...(next ? [button("More rules", () => showRules(next))] : []));
    }
    catch (error) {
        const message = error instanceof Error ? error.message : "The Rules request failed.";
        get("rule-more").replaceChildren(element("p", message), button("Retry", () => showRules(cursor)));
    }
    finally {
        panel.removeAttribute("aria-busy");
    }
}
