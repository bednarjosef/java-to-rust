package app;

import com.github.difflib.DiffUtils;
import com.github.difflib.UnifiedDiffUtils;
import com.github.difflib.patch.AbstractDelta;
import com.github.difflib.patch.Patch;
import com.github.difflib.patch.PatchFailedException;
import com.github.difflib.text.DiffRow;
import com.github.difflib.text.DiffRowGenerator;
import java.util.Arrays;
import java.util.List;

/** Compares two versions of a text, and takes one to the other. */
public class Main {
    public static void main(String[] args) throws PatchFailedException {
        List<String> before = Arrays.asList("fn main() {", "    let x = 1;", "    let y = 2;", "    print(x);", "}", "", "// end");
        List<String> after = Arrays.asList("// start", "fn main() {", "    let x = 10;", "    print(x);", "    print(x + 1);", "}", "", "// end");
        Patch<String> patch = DiffUtils.diff(before, after);
        for (AbstractDelta<String> delta : patch.getDeltas()) {
            System.out.println(delta.getType() + " " + delta.getSource().getPosition() + ":" + delta.getSource().getLines() + " -> "
                + delta.getTarget().getPosition() + ":" + delta.getTarget().getLines());
        }
        System.out.println(DiffUtils.patch(before, patch).equals(after) + " " + DiffUtils.unpatch(after, patch).equals(before));
        List<String> unified = UnifiedDiffUtils.generateUnifiedDiff("a/main.rs", "b/main.rs", before, patch, 2);
        unified.forEach(System.out::println);
        Patch<String> read = UnifiedDiffUtils.parseUnifiedDiff(unified);
        System.out.println(read.getDeltas().size() + " " + read.applyTo(before).equals(after));
        DiffRowGenerator rows = DiffRowGenerator.create().showInlineDiffs(true).inlineDiffByWord(true).oldTag(f -> "~").newTag(f -> "**").build();
        for (DiffRow row : rows.generateDiffRows(Arrays.asList("This is a test sentence.", "This is the second line.", "And here is the finish."),
                Arrays.asList("This is a test for diffutils.", "This is the second line."))) {
            System.out.println("|" + row.getTag() + "|" + row.getOldLine() + "|" + row.getNewLine() + "|");
        }
        System.out.println(DiffUtils.diffInline("ABCABBA", "CBABAC").getDeltas().size());
        try {
            DiffUtils.patch(Arrays.asList("something", "else"), patch);
        } catch (PatchFailedException e) {
            System.out.println("failed: " + e.getMessage());
        }
    }
}
