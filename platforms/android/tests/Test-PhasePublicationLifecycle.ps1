param(
    [string]$JavaHome = $env:JAVA_HOME,
    [string]$GradleUserHome = $(if ($env:GRADLE_USER_HOME) { $env:GRADLE_USER_HOME } else { Join-Path $env:USERPROFILE '.gradle' })
)
$ErrorActionPreference = 'Stop'

# Uses the project's already-cached Kotlin compiler; no Gradle or device task.
$androidRoot = Split-Path $PSScriptRoot
$source = Get-Content -LiteralPath (Join-Path $androidRoot 'app/src/main/java/org/advhd/probe/MainActivity.kt') -Raw -Encoding utf8
$helper = [regex]::Match($source, '(?ms)^private fun acceptPhasePublication\(\r?\n.*?^}')
if (-not $helper.Success) { throw 'Production acceptPhasePublication helper was not found.' }
$build = Get-Content -LiteralPath (Join-Path $androidRoot 'build.gradle.kts') -Raw
$version = [regex]::Match($build, 'id\("org\.jetbrains\.kotlin\.android"\) version "([^"]+)"').Groups[1].Value
if (-not $version) { throw 'Project Kotlin plugin version was not found.' }
$cacheRoot = Join-Path $GradleUserHome 'caches/modules-2/files-2.1'

function Get-CachedArtifact([string]$Group, [string]$Artifact, [string]$Version, [string]$Extension = 'jar') {
    $directory = Join-Path $cacheRoot "$Group/$Artifact/$Version"
    $files = @(Get-ChildItem -LiteralPath $directory -Recurse -File -Filter "$Artifact-$Version.$Extension")
    if ($files.Count -ne 1) { throw "Expected one cached $Artifact-$Version.$Extension; run the Android Kotlin build first." }
    $files[0].FullName
}

$compiler = Get-CachedArtifact 'org.jetbrains.kotlin' 'kotlin-compiler-embeddable' $version
[xml]$compilerPom = Get-Content -LiteralPath (Get-CachedArtifact 'org.jetbrains.kotlin' 'kotlin-compiler-embeddable' $version 'pom') -Raw
$compilerJars = @($compiler)
foreach ($dependency in $compilerPom.project.dependencies.dependency) {
    $compilerJars += Get-CachedArtifact $dependency.groupId $dependency.artifactId $dependency.version
}
$stdlib = Get-CachedArtifact 'org.jetbrains.kotlin' 'kotlin-stdlib' $version
[xml]$stdlibPom = Get-Content -LiteralPath (Get-CachedArtifact 'org.jetbrains.kotlin' 'kotlin-stdlib' $version 'pom') -Raw
$annotationDependency = $stdlibPom.project.dependencies.dependency | Where-Object artifactId -EQ 'annotations'
$annotations = Get-CachedArtifact $annotationDependency.groupId $annotationDependency.artifactId $annotationDependency.version
$compilerJars += $annotations
$java = if ($JavaHome) { Join-Path $JavaHome 'bin/java.exe' } else { (Get-Command java -CommandType Application).Source }

$tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$workDirectory = Join-Path $tempRoot ('advhd-phase-publication-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $workDirectory | Out-Null
try {
    $harness = Join-Path $workDirectory 'PhasePublicationHarness.kt'
    $outputJar = Join-Path $workDirectory 'phase-publication-tests.jar'
    $test = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'PhasePublicationLifecycleTest.kt') -Raw -Encoding utf8
    [IO.File]::WriteAllText($harness, $helper.Value + "`n`n" + $test, [Text.UTF8Encoding]::new($false))
    & $java -cp ($compilerJars -join [IO.Path]::PathSeparator) org.jetbrains.kotlin.cli.jvm.K2JVMCompiler `
        -no-stdlib -no-reflect -classpath "$stdlib$([IO.Path]::PathSeparator)$annotations" -d $outputJar $harness
    if ($LASTEXITCODE -ne 0) { throw "Kotlin test compilation failed ($LASTEXITCODE)." }
    & $java -cp "$outputJar$([IO.Path]::PathSeparator)$stdlib" PhasePublicationHarnessKt
    if ($LASTEXITCODE -ne 0) { throw "Phase publication tests failed ($LASTEXITCODE)." }
} finally {
    $resolvedWork = [IO.Path]::GetFullPath($workDirectory)
    if (-not $resolvedWork.StartsWith($tempRoot, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Temporary cleanup escaped its intended directory: $resolvedWork"
    }
    Remove-Item -LiteralPath $resolvedWork -Recurse -Force
}
