// Every public address the app points to lives here.
// TODO before the first release: set the contact e-mail.
window.LIKARDESK_LINKS = (() => {
  const repo = "https://github.com/outsourcestudio/likardesk";
  const email = ""; // PLACEHOLDER: while empty, "Contact us" opens the GitHub form
  return {
    repo,
    donate: `${repo}/blob/main/DONATE.md`,
    donateUk: `${repo}/blob/main/DONATE.uk.md`,
    contact: email ? `mailto:${email}` : `${repo}/issues/new/choose`,
  };
})();
