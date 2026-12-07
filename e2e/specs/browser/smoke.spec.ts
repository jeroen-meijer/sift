describe("Sift shell (browser mode)", () => {
  it("opens first run and lets users reach Settings before adding audio", async () => {
    await browser.setWindowSize(500, 500);
    await browser.url("http://localhost:1420/e2e/fixtures/empty-library.html");
    const firstLaunch = await $(".first-launch");
    await firstLaunch.waitForExist({ timeout: 15_000 });
    await expect(firstLaunch.$("button")).toHaveText("Choose a folder…");
    await expect($("html")).toHaveAttribute("data-theme", "cobalt");
    await $(".titlebar-settings").click();
    await expect($(".settings-sections h2")).toHaveText("Appearance");
    await $(".settings-nav").$("button=Shortcuts").click();
    await expect($(".settings-sections h2")).toHaveText("Shortcuts");
    await $(".settings-nav").$("button=About").click();
    await expect($(".settings-sections h2")).toHaveText("About");
    await expect($("button=Check for updates")).toBeDisplayed();
  });
});
