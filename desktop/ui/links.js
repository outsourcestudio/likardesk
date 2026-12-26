// Every public address the app points to lives here.
// TODO before the first release: set the contact e-mail.
window.LIKARDESK_LINKS = (() => {
  const repo = "https://github.com/outsourcestudio/likardesk";
  const email = ""; // PLACEHOLDER: while empty, "Contact us" opens the GitHub form
  return {
    repo,
    donate: `${repo}/blob/main/DONATE.md`,
    // Translated donation pages by interface language; the rest get the English one
    donateIn: Object.fromEntries(
      ["uk", "fr", "es", "pt", "zh-CN"].map((lang) => [lang, `${repo}/blob/main/DONATE.${lang}.md`])
    ),
    contact: email ? `mailto:${email}` : `${repo}/issues/new/choose`,
  };
})();
