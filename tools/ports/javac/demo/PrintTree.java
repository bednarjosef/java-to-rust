package demo;

import java.io.IOException;
import java.io.PrintWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import jc.tools.javac.file.JavacFileManager;
import jc.tools.javac.parser.JavacParser;
import jc.tools.javac.parser.ParserFactory;
import jc.tools.javac.tree.JCTree.JCCompilationUnit;
import jc.tools.javac.tree.Pretty;
import jc.tools.javac.util.Context;

/** Reads Java files with the parser of the compiler, and prints the trees with its printer. */
public class PrintTree {
    public static void main(String[] args) throws IOException {
        PrintWriter out = new PrintWriter(System.out);
        for (String file : args) {
            Context context = new Context();
            JavacFileManager.preRegister(context);
            String text = Files.readString(Path.of(file));
            JavacParser parser = ParserFactory.instance(context).newParser(text, false, true, true);
            JCCompilationUnit unit = parser.parseCompilationUnit();
            new Pretty(out, true).printUnit(unit, null);
        }
        out.flush();
    }
}
