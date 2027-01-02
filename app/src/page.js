// Runs in the page that is open in Eden's browser. `what` is one of "look",
// "point", "act" and "read". Whatever comes back is only what the page shows.
(what, id, action, text) => {
  const FOUND = "__edenFound";
  const LIMIT = 2500;
  const SECRET = /passw|passcode|passphrase|kennwort|\bpwd\b|\bpin\b|card.?(number|no\b)|cvc|cvv|security.?code|iban|\bssn\b|one.?time|\botp\b/i;
  const SEARCH = /search|suche|find\b|بحث/i;
  const PRESS = "a[href],button,summary,select,textarea,input:not([type=hidden]),[contenteditable=''],[contenteditable=true],[role=button],[role=link],[role=tab],[role=menuitem],[role=menuitemradio],[role=menuitemcheckbox],[role=checkbox],[role=radio],[role=switch],[role=option],[role=combobox],[role=textbox],[role=searchbox],[onclick]";
  // In a form, `title` and others can be a field with that name instead of words.
  const clean = (words) => (/^(string|number)$/.test(typeof words) ? String(words) : "").replace(/\s+/g, " ").trim();
  const scrolls = (e) => e.scrollHeight > e.clientHeight + 60 && e.clientHeight > 80 && /auto|scroll/.test(getComputedStyle(e).overflowY);

  /** What a label says, without what is in the field that it belongs to. */
  function label(l) {
    const copy = l.cloneNode(true);
    for (const field of copy.querySelectorAll("select,textarea,input,button")) field.remove();
    return copy.textContent;
  }
  const labels = (e) => [...(e.labels ?? [])].map(label).join(" ");

  function name(e) {
    const by = e.getAttribute("aria-labelledby")?.split(/\s+/).map((i) => e.getRootNode().getElementById?.(i)?.textContent).join(" ");
    const typed = e.matches("input,textarea,select,[contenteditable]");
    const button = e.matches("input[type=submit],input[type=button],input[type=reset]");
    return clean(by || e.getAttribute("aria-label") || labels(e) || (button && e.value) || (!typed && e.innerText) || e.getAttribute("placeholder") || e.getAttribute("title") || e.querySelector?.("img[alt]")?.alt || e.querySelector?.("svg title")?.textContent || (typed && e.name) || (button && e.type)).slice(0, 300);
  }

  /** Where the address of a link leads without any script. */
  const leads = (e) => /^https?:$/.test(e.protocol ?? "") && e.getAttribute("href") !== "#" && !e.getAttribute("role");

  function role(e) {
    const own = e.getAttribute("role");
    if (e.tagName === "A") return leads(e) ? "link" : own || "button";
    if (own) return own;
    if (e.tagName === "SELECT") return "combobox";
    if (e.tagName === "TEXTAREA" || e.isContentEditable) return "textbox";
    if (e.tagName !== "INPUT") return "button";
    if (/^(checkbox|radio)$/.test(e.type)) return e.type;
    if (/^(submit|button|reset|image|file|color)$/.test(e.type)) return "button";
    return "textbox";
  }

  function item(e, depth, seen) {
    const kind = role(e);
    const types = /^(textbox|searchbox|combobox)$/.test(kind) && e.matches("input,textarea,select,[contenteditable]");
    const about = [e.name, e.id, e.autocomplete, e.placeholder, e.getAttribute("aria-label"), labels(e)].join(" ");
    const secret = e.type === "password" || (types && (/^cc-|one-time-code|password/.test(e.autocomplete ?? "") || SECRET.test(about)));
    const states = [];
    if (!seen) states.push("offscreen");
    const on = e.checked ?? { true: true, false: false }[e.getAttribute("aria-checked")];
    if (/checkbox|radio|switch/.test(kind) && on !== undefined) states.push(on ? "checked" : "unchecked");
    if (e.getAttribute("aria-selected") === "true") states.push("selected");
    const wide = e.tagName === "SUMMARY" ? String(e.parentElement.open) : e.getAttribute("aria-expanded");
    if (wide) states.push(wide === "true" ? "expanded" : "collapsed");
    if (e.getRootNode().activeElement === e) states.push("focused");
    const dead = e.disabled || e.getAttribute("aria-disabled") === "true";
    let value = "";
    if (types && !secret) value = e.tagName === "SELECT" ? `${clean(e.selectedOptions[0]?.text)} (of: ${[...e.options].map((o) => clean(o.text)).join(", ")})` : clean(e.value ?? e.innerText);
    const search = kind === "searchbox" || e.type === "search" || (types && e.tagName !== "TEXTAREA" && (e.name === "q" || SEARCH.test(about) || !!e.closest("[role=search]")));
    return {
      role: search ? "searchbox" : kind,
      name: name(e),
      value: value.slice(0, 1500),
      states: dead ? [...states, "disabled"] : states,
      actions: dead ? [] : types ? (e.readOnly ? ["press"] : e.tagName === "SELECT" ? ["set_text"] : ["set_text", "press"]) : ["press"],
      protected: secret,
      depth,
    };
  }

  function look() {
    const items = [];
    const elements = [];
    const add = (e, made) => {
      if (items.length >= LIMIT) return;
      elements.push(e);
      items.push({ id: `@e${items.length + 1}`, value: "", states: [], actions: [], protected: false, ...made });
    };
    const page = document.scrollingElement ?? document.documentElement;
    const ways = (e) => [e.scrollTop > 4 && "scroll_up", e.scrollTop + e.clientHeight < e.scrollHeight - 4 && "scroll_down"].filter(Boolean);
    add(page, { role: "page", name: clean(document.title) || location.hostname, actions: ways(page), depth: 0 });

    /** One strange element should not hide the rest of the page. */
    function walk(e, depth, left, top) {
      try { visit(e, depth, left, top); } catch {}
    }

    /** `left` and `top` say where the page that `e` is in begins. */
    function visit(e, depth, left, top) {
      if (items.length >= LIMIT || e.nodeType !== 1 || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|svg|HEAD)$/.test(e.tagName)) return;
      if (e.hasAttribute("data-eden")) return;
      if (e.checkVisibility?.({ visibilityProperty: true }) === false) {
        if (getComputedStyle(e).display === "contents") for (const child of e.shadowRoot?.children ?? e.children) walk(child, depth, left, top);
        return;
      }
      // The field has this as its name.
      if (e.tagName === "LABEL" && e.control && !e.contains(e.control) && !e.querySelector(PRESS)) return;
      const box = e.getBoundingClientRect();
      const seen = box.bottom + top > 0 && box.top + top < innerHeight && box.right + left > 0 && box.left + left < innerWidth && box.width > 0;
      if (e.tagName === "IFRAME") {
        // Pages of other sites cannot be read from here.
        let inside;
        try { inside = e.contentDocument?.body; } catch {}
        if (inside) walk(inside, depth + 1, left + box.left, top + box.top);
        else if (box.width > 40 && box.height > 40) add(e, { role: "frame", name: clean(e.title) || "Part of another site that cannot be read", states: seen ? [] : ["offscreen"], depth });
        return;
      }
      if (e.matches(PRESS) || (getComputedStyle(e).cursor === "pointer" && !e.querySelector(PRESS) && getComputedStyle(e.parentElement ?? e).cursor !== "pointer")) {
        add(e, item(e, depth, seen));
        // A whole card can be a button and have others in it.
        if (e.matches("a,button,select,textarea,input,[contenteditable]") || !e.querySelector(PRESS)) return;
      } else if (e.tagName === "IMG") {
        if (clean(e.alt)) add(e, { role: "image", name: clean(e.alt).slice(0, 300), states: seen ? [] : ["offscreen"], depth });
        return;
      } else if (e !== document.body && !e.shadowRoot && !e.querySelector(`${PRESS},iframe,img[alt]`) && ![...e.children].some((c) => !/^inline/.test(getComputedStyle(c).display))) {
        const words = clean(e.innerText);
        if (words) add(e, { role: /^H[1-6]$/.test(e.tagName) ? "heading" : "text", name: words.slice(0, 1500), states: seen ? [] : ["offscreen"], depth });
        return;
      } else if (e !== document.body && scrolls(e)) {
        add(e, { role: "scroll area", name: clean(e.getAttribute("aria-label")), states: seen ? [] : ["offscreen"], actions: ways(e), depth });
      }
      const inside = e.tagName === "SLOT" ? e.assignedNodes() : (e.shadowRoot ?? e).childNodes;
      for (const child of inside.length || e.tagName !== "SLOT" ? inside : e.childNodes) {
        if (child.nodeType === 1) walk(child, depth + 1, left, top);
        else if (child.nodeType === 3 && clean(child.data) && !(e.tagName === "LABEL" && e.control)) add(e, { role: "text", name: clean(child.data).slice(0, 1500), states: seen ? [] : ["offscreen"], depth: depth + 1 });
      }
    }
    if (document.body) walk(document.body, 1, 0, 0);
    Object.defineProperty(window, FOUND, { value: { address: location.href, elements }, configurable: true, writable: true });
    return { items };
  }

  function element() {
    const found = window[FOUND];
    const e = found?.address === location.href ? found.elements[Number(id.slice(2)) - 1] : undefined;
    if (!e?.isConnected) throw new Error("the page changed in the meantime");
    return e;
  }

  /** A gold ring around what Eden is about to use. */
  function point() {
    const e = element();
    if (e === document.scrollingElement) return {};
    e.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
    let { left, top, width, height } = e.getBoundingClientRect();
    for (let view = e.ownerDocument.defaultView; view && view !== window; view = view.parent) {
      const frame = view.frameElement?.getBoundingClientRect();
      left += frame?.left ?? 0;
      top += frame?.top ?? 0;
    }
    const ring = document.createElement("div");
    ring.setAttribute("data-eden", "");
    ring.setAttribute("aria-hidden", "true");
    ring.style.cssText = `all:initial;position:fixed;z-index:2147483647;pointer-events:none;box-sizing:border-box;left:${left - 6}px;top:${top - 6}px;width:${width + 12}px;height:${height + 12}px;border:4px solid #F9C106;border-radius:14px;box-shadow:0 0 0 2px #12110A,inset 0 0 0 2px #12110A`;
    document.documentElement.append(ring);
    setTimeout(() => ring.remove(), 1100);
    return {};
  }

  function write(e) {
    if (e.tagName === "SELECT") {
      const wanted = clean(text).toLowerCase();
      const all = [...e.options];
      const option = all.find((o) => clean(o.text).toLowerCase() === wanted) ?? all.find((o) => clean(o.text).toLowerCase().includes(wanted));
      if (!option) throw new Error("there is no such choice in the list");
      e.value = option.value;
    } else if (e.isContentEditable) {
      const all = e.ownerDocument.createRange();
      all.selectNodeContents(e);
      const chosen = e.ownerDocument.defaultView.getSelection();
      chosen.removeAllRanges();
      chosen.addRange(all);
      if (!e.ownerDocument.execCommand("insertText", false, text)) throw new Error("this field takes no text");
      return;
    } else {
      // Around what frameworks put over the field to follow it.
      const kind = e.ownerDocument.defaultView[e.tagName === "TEXTAREA" ? "HTMLTextAreaElement" : "HTMLInputElement"];
      Object.getOwnPropertyDescriptor(kind.prototype, "value").set.call(e, text);
    }
    e.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, data: text, inputType: "insertText" }));
    e.dispatchEvent(new Event("change", { bubbles: true }));
  }

  function act() {
    const e = element();
    if (action === "scroll_up" || action === "scroll_down") {
      const way = action === "scroll_up" ? -1 : 1;
      const before = e.scrollTop;
      e.scrollBy({ top: way * 0.8 * (e === document.scrollingElement ? innerHeight : e.clientHeight), behavior: "instant" });
      if (e.scrollTop === before) throw new Error("it does not go any further");
      return {};
    }
    // The page may have turned it into one since.
    if (action !== "press" && item(e, 0, true).protected) throw new Error("this field is for the user alone");
    e.focus({ preventScroll: true });
    if (action === "type" || action === "enter") write(e);
    if (action === "press") {
      const { left, top, width, height } = e.getBoundingClientRect();
      const at = { bubbles: true, cancelable: true, composed: true, clientX: left + width / 2, clientY: top + height / 2, view: e.ownerDocument.defaultView };
      for (const [Kind, type] of [[PointerEvent, "pointerdown"], [MouseEvent, "mousedown"], [PointerEvent, "pointerup"], [MouseEvent, "mouseup"]]) e.dispatchEvent(new Kind(type, { ...at, pointerType: "mouse", isPrimary: true }));
      e.click();
    }
    if (action === "enter") {
      const key = { key: "Enter", code: "Enter", keyCode: 13, which: 13, bubbles: true, cancelable: true, composed: true };
      const goes = ["keydown", "keypress"].every((type) => e.dispatchEvent(new KeyboardEvent(type, key)));
      if (goes && e.form) e.form.requestSubmit();
      e.dispatchEvent(new KeyboardEvent("keyup", key));
    }
    return {};
  }

  function read() {
    const body = document.body;
    const main = document.querySelector("main,[role=main]") ?? (document.querySelectorAll("article").length === 1 ? document.querySelector("article") : null);
    const words = main?.innerText?.trim().length > 200 ? main.innerText : body?.innerText ?? "";
    return { title: clean(document.title), selected: String(getSelection()).trim().slice(0, 4000), text: words.replace(/[ \t\u00a0]+/g, " ").replace(/\s*\n\s*\n\s*/g, "\n\n").trim() };
  }

  try {
    return { look, point, act, read }[what]();
  } catch (error) {
    return { error: String(error?.message ?? error).slice(0, 200) };
  }
}
