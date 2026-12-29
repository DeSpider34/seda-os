// Navigateur de la Bulle : profil jetable, sans compte, sans mémoire et sans mise en scène.
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.startup.page", 0);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.sessionstore.resume_from_crash", false);
user_pref("browser.cache.disk.enable", false);
user_pref("browser.tabs.warnOnClose", false);
user_pref("browser.newtabpage.enabled", false);
user_pref("termsofuse.bypassNotification", true);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("datareporting.healthreport.uploadEnabled", false);
user_pref("toolkit.telemetry.unified", false);
user_pref("app.shield.optoutstudies.enabled", false);
user_pref("identity.fxaccounts.enabled", false);
user_pref("signon.rememberSignons", false);
user_pref("extensions.formautofill.addresses.enabled", false);
user_pref("extensions.formautofill.creditCards.enabled", false);
// Prévient quand un site n'est pas chiffré.
user_pref("dom.security.https_only_mode", true);
// Ni caméra, ni micro, ni position, ni notifications : la question n'est même pas posée.
user_pref("permissions.default.camera", 2);
user_pref("permissions.default.microphone", 2);
user_pref("permissions.default.geo", 2);
user_pref("permissions.default.desktop-notification", 2);
// Ne révèle pas les adresses de la bulle.
user_pref("media.peerconnection.ice.default_address_only", true);
// Bandeau coloré : on sait toujours que l'on est dans une bulle.
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);
user_pref("intl.locale.requested", "");
