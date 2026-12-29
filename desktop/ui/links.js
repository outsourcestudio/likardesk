// Every public address the app points to lives here.
window.LIKARDESK_LINKS = (() => {
  const repo = "https://github.com/outsourcestudio/likardesk";
  const email = "stetris@gmail.com";
  return {
    repo,
    releases: `${repo}/releases/latest`,
    releaseOf: (version) => `${repo}/releases/tag/v${version}`,
    donate: `${repo}/blob/main/DONATE.md`,
    // Translated donation pages by interface language; the rest get the English one
    donateIn: Object.fromEntries(
      ["uk", "fr", "es", "pt", "zh-CN"].map((lang) => [lang, `${repo}/blob/main/DONATE.${lang}.md`])
    ),
    email,
    contact: `mailto:${email}?subject=LikarDesk`,
  };
})();
