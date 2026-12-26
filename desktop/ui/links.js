// Every public address the app points to lives here.
window.LIKARDESK_LINKS = (() => {
  const repo = "https://github.com/outsourcestudio/likardesk";
  const email = "stetris@gmail.com";
  return {
    repo,
    donate: `${repo}/blob/main/DONATE.md`,
    // Translated donation pages by interface language; the rest get the English one
    donateIn: Object.fromEntries(
      ["uk", "fr", "es", "pt", "zh-CN"].map((lang) => [lang, `${repo}/blob/main/DONATE.${lang}.md`])
    ),
    email,
    contact: `mailto:${email}?subject=LikarDesk`,
  };
})();
