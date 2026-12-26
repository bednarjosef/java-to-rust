package app;

import java.io.PrintWriter;
import java.io.StringWriter;
import java.util.Arrays;
import org.apache.commons.cli.AlreadySelectedException;
import org.apache.commons.cli.CommandLine;
import org.apache.commons.cli.CommandLineParser;
import org.apache.commons.cli.DefaultParser;
import org.apache.commons.cli.HelpFormatter;
import org.apache.commons.cli.Option;
import org.apache.commons.cli.OptionGroup;
import org.apache.commons.cli.Options;
import org.apache.commons.cli.ParseException;

/** A tool for archives that takes its options from the command line. */
public class Main {
    static Options options() {
        Options options = new Options();
        options.addOption("h", "help", false, "print this message");
        options.addOption(Option.builder("f").longOpt("file").hasArg().argName("NAME").desc("the archive to work on, which can be a name with a long directory in front of it").required().build());
        options.addOption(Option.builder("D").argName("property=value").numberOfArgs(2).valueSeparator().desc("use the value for the property").build());
        options.addOption(Option.builder().longOpt("level").hasArg().argName("N").desc("how hard to compress").build());
        OptionGroup what = new OptionGroup();
        what.addOption(new Option("c", "create", false, "make an archive"));
        what.addOption(new Option("x", "extract", false, "take one apart"));
        options.addOptionGroup(what);
        options.addOption("v", "say what happens");
        return options;
    }

    static void run(String... args) {
        CommandLineParser parser = new DefaultParser();
        System.out.println("> " + String.join(" ", args));
        try {
            CommandLine line = parser.parse(options(), args);
            System.out.println("file " + line.getOptionValue("f") + " level " + line.getOptionValue("level", "6") + " create " + line.hasOption('c')
                    + " verbose " + line.hasOption("v"));
            System.out.println("rest " + line.getArgList() + " " + Arrays.toString(line.getOptionValues("D")));
            for (Option o : line.getOptions()) {
                System.out.println("  " + o.getOpt() + " " + o.getLongOpt() + " " + o.getValuesList());
            }
        } catch (AlreadySelectedException e) {
            System.out.println("both: " + e.getMessage() + " " + e.getOption().getOpt());
        } catch (ParseException e) {
            System.out.println(e.getClass().getSimpleName() + ": " + e.getMessage());
        }
    }

    public static void main(String[] args) {
        run("-c", "-f", "a.zip", "one", "two");
        run("--file=b.zip", "--extract", "-Da=1", "-D", "b=2", "--level", "9", "-v", "--", "-c");
        run("-c");
        run("-cx", "-f", "x");
        run("-f");
        run("-f", "x", "--lev", "3", "--wrong");
        run("-vcfname", "z");
        StringWriter out = new StringWriter();
        PrintWriter to = new PrintWriter(out);
        HelpFormatter help = new HelpFormatter();
        help.printHelp(to, 70, "archive [options] files", "What it can do:", options(), 2, 3, "See the manual.", true);
        to.flush();
        System.out.print(out);
    }
}
