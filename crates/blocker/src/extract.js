// Run once per uBlock release, in a page of Inkr's own that is never shown: loads uBlock's scriptlet
// modules and reports every registered function in the format the matcher reads (ADR-009).
const host = window.chrome.webview;

const base64 = text => {
  let binary = '';
  for (const byte of new TextEncoder().encode(text)) binary += String.fromCharCode(byte);
  return btoa(binary);
};

try {
  const { builtinScriptlets } = await import('./js/resources/scriptlets.js');
  const resources = builtinScriptlets.map((scriptlet, index) => {
    const helper = scriptlet.name.endsWith('.fn');
    let source = scriptlet.fn.toString();
    // A scriptlet is called by name, which the matcher reads off a source starting `function name(`.
    if (!helper && !/^function\s+[^(){}\s]+\s*\(/.test(source)) {
      source = `function inkrScriptlet${index}(...args) {\nreturn (${source}).apply(this, args);\n}`;
    }
    return {
      name: scriptlet.name,
      aliases: scriptlet.aliases || [],
      kind: { mime: helper ? 'fn/javascript' : 'application/javascript' },
      content: base64(source),
      dependencies: (scriptlet.dependencies || []).map(d => (typeof d === 'function' ? d.details.name : d)),
      // "Trusted" scriptlets can set cookies and rewrite answers; no list is given that right.
      permission: scriptlet.requiresTrust ? 1 : 0,
    };
  });
  host.postMessage({ resources });
} catch (error) {
  host.postMessage({ error: String(error) });
}
