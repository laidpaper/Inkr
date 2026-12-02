// Generic element hiding: tells the browser which class names and ids the document uses, each once,
// and the browser answers with a style for those the filter lists hide anywhere.
(() => {
  const host = window.chrome && window.chrome.webview;
  if (!host || !document.documentElement) return;
  // A page that keeps inventing names is not listened to for ever.
  const LIMIT = 20000, BATCH = 2000, LONGEST = 200;
  const seen = new Set();
  let classes = [], ids = [], waiting = false, count = 0;

  const add = (list, mark, name) => {
    if (!name || name.length > LONGEST || count >= LIMIT || seen.has(mark + name)) return;
    seen.add(mark + name);
    count++;
    list.push(name);
  };
  const note = element => {
    if (element.id && typeof element.id === 'string') add(ids, '#', element.id);
    for (const name of element.classList) add(classes, '.', name);
  };
  const scan = node => {
    if (node.nodeType !== 1) return;
    note(node);
    for (const element of node.querySelectorAll('[id],[class]')) note(element);
  };
  const send = () => {
    waiting = false;
    while (classes.length || ids.length) {
      host.postMessage({ inkr: 'hide', classes: classes.splice(0, BATCH), ids: ids.splice(0, BATCH) });
    }
  };
  const later = () => {
    if (!waiting && (classes.length || ids.length)) {
      waiting = true;
      setTimeout(send, 50);
    }
  };
  new MutationObserver(changes => {
    for (const change of changes) {
      if (change.type === 'attributes') note(change.target);
      else for (const node of change.addedNodes) scan(node);
    }
    later();
  }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'id'] });
  scan(document.documentElement);
  later();
})();
