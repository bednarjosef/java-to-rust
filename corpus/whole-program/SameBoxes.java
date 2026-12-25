import java.util.*;
public class SameBoxes {
  static String kind(Map<String, Boolean> seen, String name) {
    if (seen.get(name) == Boolean.FALSE) return "declared";
    if (seen.get(name) != Boolean.TRUE) return "unknown";
    return "defined";
  }
  public static void main(String[] args) {
    Map<String, Boolean> seen = new HashMap<>();
    seen.put("a", true); seen.put("b", false);
    for (String n : List.of("a", "b", "c")) System.out.println(n + " " + kind(seen, n));
    Integer x = 5, y = args.length == 0 ? 5 : null; System.out.println(x == y);
    String s = "yes", t = args.length == 0 ? "yes" : null; System.out.println(s == t);
  }
}
