describe("Sift shell (native e2e)", () => {
  it("shows the main window webview", async () => {
    const root = await $("#root");
    await root.waitForExist({ timeout: 30_000 });
    await expect(root).toBeExisting();
  });

  it("disables scrolling and rubber-banding at the window boundary", async () => {
    await $(".app-shell").waitForExist();
    const viewport = await $("html");
    expect((await viewport.getCSSProperty("overflow-y")).value).toBe("hidden");
    expect((await viewport.getCSSProperty("overscroll-behavior-y")).value).toBe("none");
  });
});
