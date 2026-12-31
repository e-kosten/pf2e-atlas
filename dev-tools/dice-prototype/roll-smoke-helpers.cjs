const assert = require("node:assert/strict");

// Keep the real evaluator response out of the document until the pending state
// has been inspected. Release it even when an assertion fails.
async function requestRoll(page, button, { whilePending, status = 200 } = {}) {
  async function trigger() {
    if (!whilePending) return button.click();
    let release;
    const gate = new Promise((resolve) => { release = resolve; });
    const hold = async (route) => {
      await gate;
      await route.continue();
    };
    await page.route("**/roll", hold, { times: 1 });
    try {
      await button.click();
      await whilePending();
    } finally {
      release();
    }
  }
  const [response] = await Promise.all([page.waitForResponse("**/roll"), trigger()]);
  assert.equal(response.status(), status, "Unexpected roll response");
  return response;
}

module.exports = { requestRoll };
