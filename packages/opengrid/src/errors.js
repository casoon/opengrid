// Errors of the loader's own.

/**
 * An `Error` of the loader's own with a `code` a page can branch on (issue
 * #16), in the style of the server's: the sentence is for the developer, the
 * code for the page. The codes are frozen in
 * crates/opengrid-web-components/src/api.rs, which reads them from the calls
 * of this function.
 */
export function coded(code, message) {
  const error = new Error(message);
  error.code = code;
  return error;
}
