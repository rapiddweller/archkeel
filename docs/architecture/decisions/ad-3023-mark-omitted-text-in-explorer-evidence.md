# AD-3023: Mark omitted text in Explorer evidence

Source excerpts and verdict answers have size limits. A reader must know when text is missing.

- Keep the 4096-byte limit per source line. Return the affected file line numbers in `truncated_lines`.
  Do not split a UTF-8 character at the limit. Check the digest of the whole file.
  Remove one LF or CRLF line ending. Count any other CR bytes as source text.
- Keep the 300-character limit for an untrusted rationale or gap reason from
  [AD-1084](ad-1084-the-mcp-server-answers-verdict-findings-and-unknowns-from-the-frame-in-the-snapshot.md).
  Put `truncated` on the text object. Keep page counts and cursors for rows.
- Use the same fields in Shell, HTTP and MCP replies. Studio marks omitted source text next to the line.
  If an older reply lacks the field, Studio reports that truncation is unknown.

Increasing the limits moves the problem to larger inputs. A page-level flag cannot identify the affected text.

The source checks cover 4096 and 4097 bytes, CRLF, a split Unicode character and a digest change after the limit.
The verdict checks cover 300 and 301 characters and verify that the total stays the same.
