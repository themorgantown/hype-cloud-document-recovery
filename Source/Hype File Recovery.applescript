-- Hype File Recovery 1.4 — macOS droplet and file-picker interface.
-- Compile with osacompile; install recover-hype.sh in Contents/Resources.
on run
    try
        set chosenFiles to choose file with prompt "Select downloaded .hype.pkgf files (also .hype.tar.gz, .hype.tgz, .hype.tar, .hype.zip, or a .hype file that is really an archive)." with multiple selections allowed
        my recoverItems(chosenFiles)
    on error errorText number errorNumber
        if errorNumber is not -128 then display alert "Hype File Recovery" message errorText as warning
    end try
end run

on open droppedFiles
    my recoverItems(droppedFiles)
end open

on recoverItems(inputFiles)
    set recoveredPaths to {}
    set failureCount to 0
    set failureDetails to ""
    set helperPath to POSIX path of (path to resource "recover-hype.sh")
    repeat with anItem in inputFiles
        set inputPath to POSIX path of (contents of anItem)
        try
            with timeout of 3600 seconds
                set recoveredPath to do shell script ("/bin/bash " & quoted form of helperPath & " " & quoted form of inputPath) without altering line endings
            end timeout
            set end of recoveredPaths to recoveredPath
        on error errorText
            set failureCount to failureCount + 1
            if failureCount is less than or equal to 4 then
                set failureDetails to failureDetails & return & return & inputPath & return & errorText
            end if
        end try
    end repeat
    set successCount to count of recoveredPaths
    set summaryText to (successCount as text) & " document(s) recovered; " & (failureCount as text) & " failed." & return & return & "The original archives have not been changed. Recovered files are saved next to their original archives."
    if failureCount > 0 then set summaryText to summaryText & failureDetails
    if failureCount > 4 then set summaryText to summaryText & return & return & "Only the first four errors are shown."
    if successCount is 0 then
        display alert "No documents recovered" message summaryText as warning
        return
    end if
    try
        set chosenButton to button returned of (display dialog summaryText with title "Hype File Recovery" buttons {"Done", "Show in Finder", "Open Documents"} default button "Open Documents")
    on error number -128
        return
    end try
    if chosenButton is "Show in Finder" then
        set cmd to "/usr/bin/open -R"
        repeat with aPath in recoveredPaths
            set cmd to cmd & " " & quoted form of (contents of aPath)
        end repeat
        try
            do shell script cmd
        on error errorText
            display alert "The document was recovered but could not be opened" message errorText as warning
        end try
    else if chosenButton is "Open Documents" then
        repeat with aPath in recoveredPaths
            try
                -- Launch the registered .hype application (normally Tumult Hype).
                do shell script "/usr/bin/open " & quoted form of (contents of aPath)
            on error errorText
                display alert "The document was recovered but could not be opened" message ((contents of aPath) & return & errorText) as warning
            end try
        end repeat
    end if
end recoverItems
