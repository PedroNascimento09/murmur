  var token = (function () {
    var given = new URLSearchParams(location.hash.slice(1)).get("t");
    if (given) {
      try {
        sessionStorage.setItem("dictate.token", given);
      } catch (error) {
        void error;
      }
      try {
        history.replaceState(null, "", location.pathname);
      } catch (error) {
        void error;
      }
      return given;
    }
    try {
      return sessionStorage.getItem("dictate.token") || "";
    } catch (error) {
      return "";
    }
  })();

  function errorText(value, fallback) {
    if (typeof value === "string" && value.trim()) return value;
    if (value && typeof value === "object") {
      if (typeof value.message === "string" && value.message.trim()) return value.message;
      if (typeof value.error === "string" && value.error.trim()) return value.error;
      try {
        var text = JSON.stringify(value);
        if (text && text !== "{}") return text;
      } catch (error) {
        void error;
      }
    }
    return fallback;
  }

  async function failureOf(response, fallback) {
    var payload = null;
    try {
      payload = await response.json();
    } catch (error) {
      void error;
    }
    var message = errorText(payload && (payload.error || payload.detail), response.statusText || fallback);
    if (response.status === 401) message = "Murmur restarted, so this page lost its key. Reopen Murmur and try again.";
    var failure = new Error(message);
    failure.status = response.status;
    return failure;
  }

  async function api(path, options) {
    var settings = options || {};
    var method = settings.method || "GET";
    var headers = { "x-dictate-token": token };
    if (typeof settings.body === "string") headers["content-type"] = "application/json";
    if (settings.headers) Object.keys(settings.headers).forEach(function (name) { headers[name] = settings.headers[name]; });
    var response = await fetch(path, { method: method, headers: headers, body: settings.body, signal: settings.signal });
    if (!response.ok) throw await failureOf(response, "That did not work. Try again.");
    var type = response.headers.get("content-type") || "";
    if (type.indexOf("application/json") === -1) return response.text();
    var text = await response.text();
    return text ? JSON.parse(text) : null;
  }
